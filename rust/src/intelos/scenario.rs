//! A `chronos-scenario/1` file for the model of IntelligenceOS (ADR-0076): its values, checked and with their defaults;
//! the machine it builds; and the run's trace, checks, and report. File I/O stays in `app`.

use super::check;
use super::ledger::{CHRONOS, CODEPROOF, INTELOS, SIMULATION};
use super::machine::Machine;
use super::{
    About, Binding, Change, Claim, Command, Config, Control, Entry, Envelope, Order, Project,
    Status, Step, Trained, Version,
};
use crate::core::{NodeId, SimTime};
use crate::digest::sha256;
use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::network::{trace_format, NetworkConditions, NodeBehavior, SimulatedNetwork, Topology};
use crate::scenario::fields::{at_of, int, only_keys, ranged, text};
use crate::scenario::report::{InvariantReport, ModelExtra};
use crate::scenario::SCHEMA;
use std::collections::{BTreeMap, BTreeSet};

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
/// The keys of a workload entry that say what is asked for.
const LINES: [&str; 14] = [
    "edit", "data", "project", "approve", "evaluate", "train", "read", "envelope", "deploy",
    "rollback", "promote", "gate", "serve", "ask",
];
const FAULTS: [&str; 5] = ["kill", "pause", "unreadable", "unwritable", "clock"];
pub const DEFAULT_HORIZON: i64 = 5000;
/// The name that deployments have if the file does not say.
pub const DEFAULT_ALIAS: &str = "x";
const MAX_HORIZON: i64 = 100_000;
const MAX_JITTER: i64 = 1000;
const MAX_COUNT: i64 = 1000;
const MAX_MODELS: usize = 10;
/// The source of the record that `train` writes beside its own.
const NEURALSURGEON: &str = "neuralsurgeon";
const EVENT_BUDGET: i64 = 5_000_000;

/// What the first models say of a record's time. EXP-0116 showed that it matters more often than this says.
const RECORD_TIME: &str = "A record's time is exact here. The real one is cut to whole seconds, which can matter only where an age is within a second of its limit.";
/// What the corrected models say instead.
const RECORD_TIME_AS_READ: &str = "A record's time is as the source has it: taken before the program waits for its turn to write, and cut to whole seconds. Here ten ticks are a second.";

pub const LIMITATIONS: [&str; 15] = [
    "One finite seeded run of a simulation: evidence about this run, not a proof for all runs.",
    "The model is a reading of IntelligenceOS's source at one commit, not its code; a failure here is a reason to read and test the real code, not a finding about it.",
    "A tick is one step: one read, one check, one append or one answer. Ticks give an order. A refresh of 50 ticks and a clock that jumps only place their ends in that order; nothing here says how fast or how likely anything is.",
    "What an evaluation, a training run, a comparison or another tool finds is given in the file, and so is whether a record satisfies the contract for simulations.",
    "There is one task. Not modeled: data classes and locations, prices and qualities (the first name wins), requests that stream, errors of a model, the health page, signed policies, and a policy without require_evaluation.",
    "At 209ae9f a rollback cannot say which deployment it undoes. There names is what the operator means, and the program is not told.",
    ONE_RECORD,
    "w12 has nothing to look at where no request is sent while the ledger cannot be written, as at f9a021b. w18 is silent if the deployment that an operator saw was not recorded.",
    "A ledger that can be neither read nor written is refused as one that cannot be read; the real gateway may name the other reason.",
    "The checks look for a yes that should have been a no. Only w9 looks for the reverse, a gate that a simulation makes fail. The checks and the model come from one reading of the source: what it got wrong is wrong in both.",
    "SQLite is taken at its word: an append is there in whole or not at all, and appends come one after the other. A program that waits up to 5 s for another one's transaction is not modeled, nor is losing power.",
    "A program is killed only right before one of its steps. A kill between an append and the answer is one before the step say.",
    "A ledger that cannot be written or read is so for every program at once, from one tick to another.",
    RECORD_TIME,
    "A not_exercised check had nothing to examine in this run; it is not a pass. A hypothesis is reported but does not decide the verdict.",
];

/// True of the first two revisions only. The third one has both records and was left with this text.
const ONE_RECORD: &str = "A training run writes one record here. The real one may write a second one of NeuralSurgeon's before it, which a gate counts too; a kill between the two is not modeled. Two runs of a model are taken to have one name there: under another name the record of the first one stays, and a gate without requirements goes on counting it.";
const TWO_RECORDS: &str = "A training run may write two records, NeuralSurgeon's before its own, and can end between the two. What is left then is not counted in records, and w11 does not look at it. Two runs of a model are taken to have one name there: under another name the record of the first one stays, and a gate without requirements goes on counting it.";
const HELD_ANSWER: &str = "A request to the control API that waits for another one starts when that one has answered. Where a fault holds the answer up, this is what the harness makes of it: it stops the thread that would go on with the waiting one. A slow client does not stop it.";

fn limitations(version: Version) -> Vec<&'static str> {
    let of_this = |&one: &&'static str| match one {
        RECORD_TIME if version.dates_as_read() => RECORD_TIME_AS_READ,
        ONE_RECORD if version.answers_apart() => TWO_RECORDS,
        other => other,
    };
    let held = version.answers_apart().then_some(HELD_ANSWER);
    LIMITATIONS.iter().map(of_this).chain(held).collect()
}

/// Right before which step of which command. `number` counts how often the command reaches that step, from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub command: u64,
    pub before: Step,
    pub number: i64,
}

/// What a fault does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Kill(Place),
    /// The program does nothing for so many ticks.
    Pause(Place, i64),
    Unreadable,
    Unwritable,
    /// The clock is set forward, or back if this is negative.
    Clock(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    /// When it happens; one that names a step waits for the first such step from then on.
    pub at: i64,
    pub what: What,
    /// When the ledger is well again, if ever.
    pub until: Option<i64>,
}

/// A command with its tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub at: i64,
    pub line: Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlScenario {
    pub name: String,
    pub scenario: String,
    pub version: Version,
    pub seed: i64,
    pub jitter: i64,
    /// The configuration at the start. Nobody has approved it yet.
    pub config: Config,
    pub horizon: i64,
    pub workload: Vec<Work>,
    pub faults: Vec<Fault>,
    pub description: Option<String>,
}

fn list<'a>(json: &'a Json, key: &str) -> Result<&'a [Json]> {
    match json.get(key) {
        None => Ok(&[]),
        Some(Json::Array(entries)) => Ok(entries),
        Some(_) => argument(format!("{key} must be an array")),
    }
}

impl ControlScenario {
    pub fn from_json(json: &Json) -> Result<ControlScenario> {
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
            return argument("The machine sends no messages: loss must be 0");
        }
        let Some(cluster) = json.get("cluster") else {
            return argument("Missing the key cluster");
        };
        let config = config(cluster, "cluster")?;
        let horizon = match json.get("horizon") {
            None => DEFAULT_HORIZON,
            Some(_) => ranged(json, "horizon", 1, MAX_HORIZON)?,
        };
        let workload: Vec<Work> = list(json, "workload")?
            .iter()
            .map(|entry| work(entry, horizon))
            .collect::<Result<_>>()?;
        if workload.is_empty() {
            return argument("A scenario has at least one command");
        }
        names(&config, &workload)?;
        let mut files: BTreeMap<&String, &Envelope> = BTreeMap::new();
        for (i, w) in workload.iter().enumerate() {
            if let Command::Ingest(e) = &w.line {
                if files.insert(&e.id, e).is_some_and(|other| other != e) {
                    return argument(format!("The same id is the same file: {}", e.id));
                }
            }
            if let Command::Gate { requires } = &w.line {
                let asks = requires
                    .iter()
                    .any(|r| r.split('/').next() == Some(NEURALSURGEON));
                let trains = workload
                    .iter()
                    .any(|w| matches!(w.line, Command::Train { .. }));
                if asks && trains {
                    return argument("The record of NeuralSurgeon that a training run brings is not modeled, so no gate can require it");
                }
            }
            if let Command::Rollback { saw: Some(saw), .. } = w.line {
                let earlier = &workload[..i];
                let deploys = |w: &Work| {
                    matches!(
                        w.line,
                        Command::Deploy { .. } | Command::Rollback { .. } | Command::Promote { .. }
                    )
                };
                if !earlier.get(saw as usize - 1).is_some_and(deploys) {
                    return argument(format!(
                        "saw={saw} is no earlier deploy, rollback or promote"
                    ));
                }
            }
        }
        let faults: Vec<Fault> = list(json, "faults")?
            .iter()
            .map(|entry| fault(entry, horizon, &workload, version))
            .collect::<Result<_>>()?;
        let description = match json.get("description") {
            None | Some(Json::Null) => None,
            Some(Json::Str(text)) => Some(text.clone()),
            Some(_) => return argument("description must be text or null"),
        };
        Ok(ControlScenario {
            name,
            scenario,
            version,
            seed,
            jitter,
            config,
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
            ("model", Json::str(self.version.model())),
            ("scenario", Json::str(&self.scenario)),
            ("seed", Json::int(self.seed)),
            (
                "conditions",
                Json::object([("jitter", Json::int(self.jitter)), ("loss", Json::int(0))]),
            ),
            ("cluster", config_json(&self.config)),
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

/// A deployment's name is no model's name: `deploy` refuses that before it looks at anything.
fn names(first: &Config, workload: &[Work]) -> Result<()> {
    let mut models: BTreeSet<&String> = first.models.keys().collect();
    let mut aliases = BTreeSet::new();
    for w in workload {
        match &w.line {
            Command::Change(Change::Config(config)) => models.extend(config.models.keys()),
            Command::Deploy { alias, .. }
            | Command::Rollback { alias, .. }
            | Command::Promote { alias, .. } => {
                aliases.insert(alias);
            }
            _ => {}
        }
    }
    match aliases.iter().find(|a| models.contains(*a)) {
        Some(alias) => argument(format!("{alias} is a model and the name of a deployment")),
        None => Ok(()),
    }
}

fn config(json: &Json, what: &str) -> Result<Config> {
    only_keys(json, &["models", "max_age"], what)?;
    let mut config = Config {
        max_age: match json.get("max_age") {
            None | Some(Json::Null) => None,
            Some(_) => Some(ranged(json, "max_age", 1, MAX_HORIZON)?),
        },
        ..Config::default()
    };
    for entry in list(json, "models")? {
        only_keys(entry, &["name", "weights", "base"], "model")?;
        let name = word(entry, "name")?;
        let e = Entry {
            weights: optional(entry, "weights")?,
            base: optional(entry, "base")?,
        };
        if name == "auto" || config.models.insert(name.clone(), e).is_some() {
            return argument(format!("A model's name is given once and not auto: {name}"));
        }
    }
    if config.models.is_empty() || config.models.len() > MAX_MODELS {
        return argument(format!("A configuration has 1 to {MAX_MODELS} models"));
    }
    for (name, e) in &config.models {
        if let Some(base) = e.base.as_ref() {
            if base == name || !config.models.contains_key(base) {
                return argument(format!("The base of {name} is no other model: {base}"));
            }
        }
    }
    Ok(config)
}

/// `validate_name`, and no hyphen in front, which would be an option of the program.
fn is_name(word: &str) -> bool {
    let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c);
    (1..=64).contains(&word.len()) && word.chars().all(fine) && !word.starts_with('-')
}

fn word(json: &Json, key: &str) -> Result<String> {
    let word = text(json, key)?;
    if !is_name(&word) {
        return argument(format!(
            "{key} is 1 to 64 lowercase letters, digits, hyphens, dots and underscores: {word:?}"
        ));
    }
    Ok(word)
}

/// `Requirement`: a source, or a source and a subject.
fn requirement(entry: &Json) -> Result<String> {
    if let Json::Str(text) = entry {
        let (source, subject) = text.split_once('/').unwrap_or((text, "any"));
        if is_name(source) && !subject.is_empty() && !subject.contains(char::is_whitespace) {
            return Ok(text.clone());
        }
    }
    argument("requires is an array of SOURCE or SOURCE/SUBJECT")
}

fn optional(json: &Json, key: &str) -> Result<Option<String>> {
    match json.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(_) => word(json, key).map(Some),
    }
}

fn flag(json: &Json, key: &str) -> Result<bool> {
    match json.get(key) {
        None => Ok(false),
        Some(Json::Bool(value)) => Ok(*value),
        Some(_) => argument(format!("{key} must be true or false")),
    }
}

fn one_of<T: Copy>(json: &Json, key: &str, items: &[T], word: fn(T) -> &'static str) -> Result<T> {
    let name = text(json, key)?;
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

fn or_one_of<T: Copy>(
    json: &Json,
    key: &str,
    items: &[T],
    word: fn(T) -> &'static str,
    default: T,
) -> Result<T> {
    match json.get(key) {
        None => Ok(default),
        Some(_) => one_of(json, key, items, word),
    }
}

fn alias(json: &Json) -> Result<String> {
    Ok(optional(json, "alias")?.unwrap_or_else(|| DEFAULT_ALIAS.into()))
}

/// Whether the control API is asked and not the command line.
fn by_api(json: &Json) -> Result<bool> {
    Ok(or_one_of(json, "via", &["cli", "api"], |w| w, "cli")? == "api")
}

fn work(entry: &Json, horizon: i64) -> Result<Work> {
    only_keys(entry, &[&["at", "node"][..], &LINES].concat(), "workload")?;
    let at = at_of(entry, horizon)?;
    let node = text(entry, "node")?;
    if node != "n1" {
        return argument(format!("Unknown node {node}; the machine is n1"));
    }
    let mut asked = LINES.iter().filter_map(|key| Some((*key, entry.get(key)?)));
    let (Some((kind, json)), None) = (asked.next(), asked.next()) else {
        return argument(format!("A workload entry has one of {}", LINES.join(", ")));
    };
    let only = |keys: &[&str]| only_keys(json, keys, kind);
    let status = |key| one_of(json, key, Status::ALL, Status::word);
    let line = match kind {
        "edit" => Command::Change(Change::Config(config(json, "edit")?)),
        "data" => {
            only(&["version"])?;
            Command::Change(Change::Data(ranged(json, "version", 1, MAX_COUNT)?))
        }
        "project" => {
            only(&["name", "commit", "readable"])?;
            Command::Change(Change::Project {
                name: word(json, "name")?,
                now: Project {
                    commit: ranged(json, "commit", 1, MAX_COUNT)?,
                    readable: json.get("readable").is_none() || flag(json, "readable")?,
                },
            })
        }
        "approve" => {
            only(&[])?;
            Command::Approve
        }
        "evaluate" => {
            only(&["model", "result", "part"])?;
            Command::Evaluate {
                model: word(json, "model")?,
                result: status("result")?,
                part: flag(json, "part")?,
            }
        }
        "train" => {
            only(&["model", "weights", "result"])?;
            Command::Train {
                model: word(json, "model")?,
                weights: word(json, "weights")?,
                result: one_of(json, "result", Trained::ALL, Trained::word)?,
            }
        }
        "read" => {
            only(&["subject", "report", "commit", "result"])?;
            Command::Read {
                subject: word(json, "subject")?,
                report: word(json, "report")?,
                commit: ranged(json, "commit", 1, MAX_COUNT)?,
                result: status("result")?,
            }
        }
        "envelope" => Command::Ingest(envelope(json)?),
        "deploy" => {
            only(&["alias", "model", "waive", "via"])?;
            let (waive, api) = (flag(json, "waive")?, by_api(json)?);
            if waive && api {
                return argument("The control API takes no waiver");
            }
            Command::Deploy {
                alias: alias(json)?,
                model: word(json, "model")?,
                waive,
                api,
            }
        }
        "rollback" => {
            only(&["alias", "saw", "names", "via"])?;
            let saw = match json.get("saw") {
                None => None,
                Some(_) => Some(ranged(json, "saw", 1, MAX_COUNT)? as u64),
            };
            let names = flag(json, "names")?;
            if names && saw.is_none() {
                return argument("A rollback that names a deployment says which with saw");
            }
            Command::Rollback {
                alias: alias(json)?,
                saw,
                names,
                api: by_api(json)?,
            }
        }
        "promote" => {
            only(&["alias", "model", "better", "waive"])?;
            Command::Promote {
                alias: alias(json)?,
                model: word(json, "model")?,
                better: json.get("better").is_none() || flag(json, "better")?,
                waive: flag(json, "waive")?,
            }
        }
        "gate" => {
            only(&["requires"])?;
            Command::Gate {
                requires: list(json, "requires")?
                    .iter()
                    .map(requirement)
                    .collect::<Result<_>>()?,
            }
        }
        "serve" => {
            only(&[])?;
            Command::Serve
        }
        _ => {
            only(&["model", "task"])?;
            Command::Ask {
                model: word(json, "model")?,
                task: flag(json, "task")?,
            }
        }
    };
    Ok(Work { at, line })
}

fn envelope(json: &Json) -> Result<Envelope> {
    let keys = [
        "source",
        "model",
        "subject",
        "id",
        "result",
        "weights",
        "part",
        "simulation",
        "binding",
    ];
    only_keys(json, &keys, "envelope")?;
    let about = match (optional(json, "model")?, json.get("subject")) {
        (Some(model), None) => About::Model(model),
        (None, Some(_)) => {
            let subject = text(json, "subject")?;
            if subject.is_empty() || subject.contains([' ', '/']) {
                return argument(format!("subject is one word without a slash: {subject:?}"));
            }
            About::Subject(subject)
        }
        _ => return argument("An envelope is about a model or a subject"),
    };
    let e = Envelope {
        source: word(json, "source")?,
        about,
        id: word(json, "id")?,
        result: one_of(json, "result", Status::ALL, Status::word)?,
        weights: optional(json, "weights")?,
        part: flag(json, "part")?,
        claim: or_one_of(json, "simulation", Claim::ALL, Claim::word, Claim::No)?,
        binding: or_one_of(
            json,
            "binding",
            Binding::ALL,
            Binding::word,
            Binding::Nothing,
        )?,
    };
    if [INTELOS, CODEPROOF].contains(&e.source.as_str()) {
        return argument(format!("{} has its own commands", e.source));
    }
    // The contract for simulations names their source, subject and kind. `classify` asks whoever has one of them for it.
    let about_one = matches!(&e.about, About::Subject(s) if s.starts_with(SIMULATION));
    let simulation = e.source == CHRONOS && about_one;
    if e.claim == Claim::No && (e.source == CHRONOS || about_one) {
        return argument(
            "What comes from chronos or is about simulation:NAME has to satisfy the contract: simulation is valid or false",
        );
    }
    if e.claim == Claim::Valid && !simulation {
        return argument(
            "A valid simulation comes from chronos and is about a subject simulation:NAME",
        );
    }
    let of_a_model = matches!(e.about, About::Model(_));
    if !of_a_model && (e.part || e.weights.is_some()) {
        return argument("part and weights belong to an evaluation of a model");
    }
    if of_a_model && e.binding == Binding::Commit {
        return argument("A commit belongs to an envelope about a project");
    }
    Ok(e)
}

fn fault(entry: &Json, horizon: i64, workload: &[Work], version: Version) -> Result<Fault> {
    let kind = text(entry, "kind")?;
    let own: &[&str] = match kind.as_str() {
        "kill" => &["command", "before", "number"],
        "pause" => &["command", "before", "number", "ticks"],
        "unreadable" | "unwritable" => &["until"],
        "clock" => &["by"],
        _ => {
            return argument(format!(
                "Unknown fault {kind}; the faults are {}",
                FAULTS.join(", ")
            ))
        }
    };
    only_keys(entry, &[&["at", "kind"], own].concat(), "fault")?;
    let at = at_of(entry, horizon)?;
    let place = || {
        let command = ranged(entry, "command", 1, workload.len() as i64)?;
        if matches!(workload[command as usize - 1].line, Command::Change(_)) {
            return argument(format!("Command {command} is no program"));
        }
        let steps: Vec<Step> = Step::ALL
            .iter()
            .copied()
            .filter(|s| version.has_step(*s))
            .collect();
        Ok(Place {
            command: command as u64,
            before: one_of(entry, "before", &steps, Step::word)?,
            number: match entry.get("number") {
                None => 0,
                Some(_) => ranged(entry, "number", 0, MAX_COUNT)?,
            },
        })
    };
    let mut until = None;
    let what = match kind.as_str() {
        "kill" => What::Kill(place()?),
        "pause" => What::Pause(place()?, ranged(entry, "ticks", 1, MAX_HORIZON)?),
        "clock" => What::Clock(ranged(entry, "by", -MAX_HORIZON, MAX_HORIZON)?),
        kind => {
            if entry.get("until").is_some() {
                until = Some(ranged(entry, "until", at + 1, horizon)?);
            }
            match kind {
                "unreadable" => What::Unreadable,
                _ => What::Unwritable,
            }
        }
    };
    Ok(Fault { at, what, until })
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

fn config_json(config: &Config) -> Json {
    let model = |(name, e): (&String, &Entry)| {
        let mut fields = vec![("name", Json::str(name))];
        fields.extend(e.weights.iter().map(|w| ("weights", Json::str(w))));
        fields.extend(e.base.iter().map(|b| ("base", Json::str(b))));
        object(fields)
    };
    let models = config.models.iter().map(model).collect();
    let mut fields = vec![("models", Json::Array(models))];
    fields.extend(config.max_age.map(|age| ("max_age", Json::int(age))));
    object(fields)
}

fn work_json(work: &Work) -> Json {
    let via = |api: bool| ("via", Json::str(if api { "api" } else { "cli" }));
    let bool = Json::Bool;
    let value = match &work.line {
        Command::Change(Change::Config(config)) => config_json(config),
        Command::Change(Change::Data(version)) => object(vec![("version", Json::int(*version))]),
        Command::Change(Change::Project { name, now }) => object(vec![
            ("name", Json::str(name)),
            ("commit", Json::int(now.commit)),
            ("readable", bool(now.readable)),
        ]),
        Command::Approve | Command::Serve => object(vec![]),
        Command::Evaluate {
            model,
            result,
            part,
        } => object(vec![
            ("model", Json::str(model)),
            ("result", Json::str(result.word())),
            ("part", bool(*part)),
        ]),
        Command::Train {
            model,
            weights,
            result,
        } => object(vec![
            ("model", Json::str(model)),
            ("weights", Json::str(weights)),
            ("result", Json::str(result.word())),
        ]),
        Command::Read {
            subject,
            report,
            commit,
            result,
        } => object(vec![
            ("subject", Json::str(subject)),
            ("report", Json::str(report)),
            ("commit", Json::int(*commit)),
            ("result", Json::str(result.word())),
        ]),
        Command::Ingest(e) => {
            let mut fields = vec![
                ("source", Json::str(&e.source)),
                match &e.about {
                    About::Model(name) => ("model", Json::str(name)),
                    About::Subject(name) => ("subject", Json::str(name)),
                },
                ("id", Json::str(&e.id)),
                ("result", Json::str(e.result.word())),
            ];
            fields.extend(e.weights.iter().map(|w| ("weights", Json::str(w))));
            fields.extend([
                ("part", bool(e.part)),
                ("simulation", Json::str(e.claim.word())),
                ("binding", Json::str(e.binding.word())),
            ]);
            object(fields)
        }
        Command::Deploy {
            alias,
            model,
            waive,
            api,
        } => object(vec![
            ("alias", Json::str(alias)),
            ("model", Json::str(model)),
            ("waive", bool(*waive)),
            via(*api),
        ]),
        Command::Rollback {
            alias,
            saw,
            names,
            api,
        } => {
            let mut fields = vec![("alias", Json::str(alias))];
            fields.extend(saw.map(|saw| ("saw", Json::int(saw as i64))));
            fields.extend([("names", bool(*names)), via(*api)]);
            object(fields)
        }
        Command::Promote {
            alias,
            model,
            better,
            waive,
        } => object(vec![
            ("alias", Json::str(alias)),
            ("model", Json::str(model)),
            ("better", bool(*better)),
            ("waive", bool(*waive)),
        ]),
        Command::Gate { requires } => object(vec![(
            "requires",
            Json::Array(requires.iter().map(Json::str).collect()),
        )]),
        Command::Ask { model, task } => {
            object(vec![("model", Json::str(model)), ("task", bool(*task))])
        }
    };
    Json::object([
        ("at", Json::int(work.at)),
        ("node", Json::str("n1")),
        (work.line.word(), value),
    ])
}

fn fault_json(fault: &Fault) -> Json {
    let place = |p: Place| {
        vec![
            ("command", Json::int(p.command as i64)),
            ("before", Json::str(p.before.word())),
            ("number", Json::int(p.number)),
        ]
    };
    let (kind, mut more) = match fault.what {
        What::Kill(p) => ("kill", place(p)),
        What::Pause(p, ticks) => {
            let mut more = place(p);
            more.push(("ticks", Json::int(ticks)));
            ("pause", more)
        }
        What::Unreadable => ("unreadable", vec![]),
        What::Unwritable => ("unwritable", vec![]),
        What::Clock(by) => ("clock", vec![("by", Json::int(by))]),
    };
    more.extend(fault.until.map(|until| ("until", Json::int(until))));
    let mut fields = vec![("at", Json::int(fault.at)), ("kind", Json::str(kind))];
    fields.extend(more);
    object(fields)
}

/// One run: its network with the trace, and what was made of it.
pub struct ControlRun {
    pub network: SimulatedNetwork<Control>,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub report: InvariantReport,
}

pub fn run(scenario: &ControlScenario) -> Result<ControlRun> {
    let topology = Topology::full_mesh(1, 1)?;
    // The seed draws how long the steps take; no message is ever sent.
    let conditions = NetworkConditions::seeded(scenario.seed, 0, 0)?;
    let mut network = SimulatedNetwork::new(
        topology.clone(),
        |_| -> Box<dyn NodeBehavior<Control>> { Box::new(Machine::new(scenario)) },
        conditions,
    );
    network.start()?;
    let mut order = |at: i64, order: Order| {
        network
            .schedule_input(SimTime::new(at)?, NodeId::of(1), order)
            .map(|_| ())
    };
    for (i, fault) in scenario.faults.iter().enumerate() {
        order(fault.at, Order::Fault(i))?;
        if let Some(until) = fault.until {
            order(until, Order::Over(i))?;
        }
    }
    for (i, work) in scenario.workload.iter().enumerate() {
        order(work.at, Order::Command(i as u64 + 1))?;
    }
    order(scenario.horizon, Order::End)?;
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
            limitations: limitations(scenario.version),
            measurements: checked.measurements,
        },
    );
    Ok(ControlRun {
        network,
        trace_lines: lines.len(),
        trace_sha256,
        report,
    })
}

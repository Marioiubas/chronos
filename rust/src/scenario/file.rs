//! `chronos-scenario/1` (ADR-0046): one run, named in JSON. The file is translated into a one-run plan and parsed by
//! the plan parser, so every value is checked by the code, and with the messages, that check a plan's.

use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::experiment::{ExperimentPlan, SCHEMA as PLAN_SCHEMA};

pub const SCHEMA: &str = "chronos-scenario/1";
/// The models this build knows: the educational Raft, the ComputeMesh 1.2.1 model of ADR-0047, and its 1.3.0-rc.3
/// (ADR-0053 E1), 1.3.0-rc.4 (ADR-0054), 1.3.0-rc.5 (ADR-0055) and 1.3.0-rc.6 (ADR-0056) pins.
pub const MODELS: [&str; 8] = [
    "raft",
    crate::computemesh::V1_2_1.name,
    crate::computemesh::V1_3_0_RC3.name,
    crate::computemesh::V1_3_0_RC4.name,
    crate::computemesh::V1_3_0_RC5.name,
    crate::computemesh::V1_3_0_RC6.name,
    crate::computemesh::V1_3_0_RC7.name,
    crate::computemesh::V1_3_0_RC9.name,
];
const KEYS: [&str; 8] = [
    "schema",
    "name",
    "model",
    "scenario",
    "seed",
    "conditions",
    "cluster",
    "description",
];
const CONDITION_KEYS: [&str; 3] = ["jitter", "loss", "drift"];

/// A scenario file, read and checked.
#[derive(Debug, Clone)]
pub struct ScenarioFile {
    pub name: String,
    pub model: String,
    pub scenario: String,
    pub seed: i64,
    pub jitter: i64,
    pub loss: i64,
    pub drift: Option<i64>,
    pub cluster: Option<String>,
    pub description: Option<String>,
    /// The one-run plan the file stands for, already parsed and checked.
    pub plan: ExperimentPlan,
    /// That plan's text, as the plan parser read it.
    pub plan_text: String,
}

impl ScenarioFile {
    /// Reads a scenario file: one JSON object with exactly the keys of ADR-0046. Anything else is refused.
    pub fn parse(text: &str) -> Result<ScenarioFile> {
        let json = Json::parse(text)?;
        let Json::Object(fields) = &json else {
            return argument(format!("A {SCHEMA} file is one JSON object"));
        };
        for (key, _) in fields {
            if !KEYS.contains(&key.as_str()) {
                return argument(format!(
                    "Unknown key {key} in a {SCHEMA} file; the keys are {}",
                    KEYS.join(", ")
                ));
            }
        }
        let schema = required_text(&json, "schema")?;
        if schema != SCHEMA {
            return argument(format!("Expected the schema {SCHEMA} but got {schema}"));
        }
        let name = required_text(&json, "name")?;
        let model = required_text(&json, "model")?;
        if model != "raft" {
            return Err(unknown_or_other(&model));
        }
        let scenario = required_text(&json, "scenario")?;
        let seed = required_int(&json, "seed")?;
        if seed < 0 {
            return argument(format!("The seed must not be negative: {seed}"));
        }
        let Some(conditions) = json.get("conditions") else {
            return argument("Missing the key conditions");
        };
        let Json::Object(condition_fields) = conditions else {
            return argument("conditions must be an object of jitter, loss, and optionally drift");
        };
        for (key, _) in condition_fields {
            if !CONDITION_KEYS.contains(&key.as_str()) {
                return argument(format!(
                    "Unknown condition {key}; the conditions are jitter, loss, and optionally drift"
                ));
            }
        }
        let jitter = required_int(conditions, "jitter")?;
        let loss = required_int(conditions, "loss")?;
        let drift = match conditions.get("drift") {
            None => None,
            Some(_) => Some(required_int(conditions, "drift")?),
        };
        let cluster = optional_text(&json, "cluster")?;
        let description = optional_text(&json, "description")?;
        for (key, value) in [("name", &name), ("scenario", &scenario)] {
            if value.is_empty() || value.contains(char::is_whitespace) {
                return argument(format!("{key} must be one word: {value:?}"));
            }
        }
        if let Some(line) = &cluster {
            if line.contains(['\n', '\r']) {
                return argument("cluster must be one line");
            }
        }
        let plan_text = plan_text(
            &name,
            &scenario,
            seed,
            jitter,
            loss,
            drift,
            cluster.as_deref(),
        );
        let plan = ExperimentPlan::parse(&plan_text)?;
        Ok(ScenarioFile {
            name,
            model,
            scenario,
            seed,
            jitter,
            loss,
            drift,
            cluster,
            description,
            plan,
            plan_text,
        })
    }

    /// The file's values as JSON, in a fixed order, for a report or a manifest.
    pub fn resolved(&self) -> Json {
        let mut conditions = vec![
            ("jitter".to_string(), Json::int(self.jitter)),
            ("loss".to_string(), Json::int(self.loss)),
        ];
        if let Some(drift) = self.drift {
            conditions.push(("drift".to_string(), Json::int(drift)));
        }
        Json::object([
            ("name", Json::str(&self.name)),
            ("model", Json::str(&self.model)),
            ("scenario", Json::str(&self.scenario)),
            ("seed", Json::int(self.seed)),
            ("conditions", Json::Object(conditions)),
            (
                "cluster",
                self.cluster.as_ref().map_or(Json::Null, Json::str),
            ),
        ])
    }
}

/// A scenario file of any model this build knows (ADR-0046, ADR-0047).
#[derive(Debug, Clone)]
pub enum Scenario {
    Raft(ScenarioFile),
    ComputeMesh(crate::computemesh::scenario::CmScenario),
}

impl Scenario {
    /// Reads a scenario file, choosing its reader by its `model`; each reader then refuses what its model does not take.
    pub fn parse(text: &str) -> Result<Scenario> {
        let json = Json::parse(text)?;
        match json.get("model") {
            Some(Json::Str(model)) if crate::computemesh::pin(model).is_some() => Ok(
                Scenario::ComputeMesh(crate::computemesh::scenario::CmScenario::from_json(&json)?),
            ),
            Some(Json::Str(model)) if model != "raft" => Err(unknown_or_other(model)),
            _ => Ok(Scenario::Raft(ScenarioFile::parse(text)?)),
        }
    }

    /// The model the file names.
    pub fn model(&self) -> &str {
        match self {
            Scenario::Raft(file) => &file.model,
            Scenario::ComputeMesh(scenario) => scenario.pin.name,
        }
    }
}

/// The refusal of a model the Raft reader does not read.
fn unknown_or_other(model: &str) -> crate::error::Error {
    if MODELS.contains(&model) {
        crate::error::Error::Argument(format!(
            "The model {model} has its own reader; read the file with Scenario::parse"
        ))
    } else {
        crate::error::Error::Argument(format!(
            "Unknown model {model}; this build knows {}",
            MODELS.join(", ")
        ))
    }
}

/// The one-run plan a scenario stands for.
fn plan_text(
    name: &str,
    scenario: &str,
    seed: i64,
    jitter: i64,
    loss: i64,
    drift: Option<i64>,
    cluster: Option<&str>,
) -> String {
    let mut text = format!("# {PLAN_SCHEMA} name={name}\nscenario {scenario}\n");
    if let Some(cluster) = cluster {
        text.push_str(&format!("cluster {cluster}\n"));
    }
    text.push_str(&format!(
        "seeds {seed}\nconditions jitter={jitter} loss={loss}"
    ));
    if let Some(drift) = drift {
        text.push_str(&format!(" drift={drift}"));
    }
    text.push('\n');
    text
}

fn required_text(json: &Json, key: &str) -> Result<String> {
    match json.get(key) {
        None => argument(format!("Missing the key {key}")),
        Some(Json::Str(text)) => Ok(text.clone()),
        Some(_) => argument(format!("{key} must be text")),
    }
}

fn optional_text(json: &Json, key: &str) -> Result<Option<String>> {
    match json.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(text)) => Ok(Some(text.clone())),
        Some(_) => argument(format!("{key} must be text or null")),
    }
}

fn required_int(json: &Json, key: &str) -> Result<i64> {
    match json.get(key) {
        None => argument(format!("Missing the key {key}")),
        Some(Json::Int(value)) => {
            i64::try_from(*value).or_else(|_| argument(format!("{key} is out of range: {value}")))
        }
        Some(_) => argument(format!("{key} must be an integer")),
    }
}

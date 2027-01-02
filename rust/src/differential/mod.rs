//! ADR-0052 (D1): real-system differential verification, the Chronos half. A **prediction** (`chronos-prediction/1`)
//! is what a sweep of model runs allowed; an **observation** (`chronos-observation/1`) is what a harness outside
//! Chronos saw in real runs; a **differential report** (`chronos-differential/1`) gives one verdict per property per
//! observed run. Pure: running the model and writing files are the app's (`app::differential_run`).
//!
//! Chronos never starts a ComputeMesh process: observations arrive as files, and are read strictly.

pub mod campaign;

use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::experiment::ResultTable;
use crate::scenario::report::InvariantReport;
use crate::target::{self, Target, Targets};
use std::collections::{BTreeMap, BTreeSet};

pub const PREDICTION: &str = "chronos-prediction/1";
pub const OBSERVATION: &str = "chronos-observation/1";
/// ADR-0053 E3: `/1` plus each run's `exit_codes` and `harness_only` properties. `/1` files are read as before.
pub const OBSERVATION_2: &str = "chronos-observation/2";
pub const DIFFERENTIAL: &str = "chronos-differential/1";
/// Written when any observation compared is `/2`; a comparison of `/1` files alone stays `/1`, byte for byte.
pub const DIFFERENTIAL_2: &str = "chronos-differential/2";
/// What a prediction is (ADR-0045 §3).
pub const PREDICTED_CLASS: &str = "simulated result";
/// What an observation is (ADR-0052 §6): a local run of a real system is an implementation test of it, never a
/// production observation.
pub fn observed_class(system: &dyn Target) -> String {
    format!("implementation test ({}, local host)", system.title())
}
/// A hand-written observation for tests and examples (ADR-0052 §8, D1): it was never a real run, and it says so.
pub const FIXTURE_CLASS: &str = "fixture (hand-written, no real run)";
pub const COMPARED_CLASS: &str = "comparison of a simulated result with an implementation test";
/// The runs a prediction sweeps by default, and at most.
pub const DEFAULT_RUNS: u64 = 20;
pub const MAX_RUNS: u64 = 1000;
/// The pseudo-property that compares a run's final job statuses.
pub const OUTCOME: &str = "outcome";
/// ADR-0053 E3: the pseudo-property that compares the exit status of `cmesh wait` on a job.
pub const EXIT_CODE: &str = "exit-code";
/// The code `cmesh wait` exited with, as a measurement. The versions whose rules put the exit code in the prediction
/// (rc.4 to rc.9) have it beside a property named [`EXIT_CODE`]; for the others a `/2` observation's code is compared
/// with the predicted outcomes.
pub const WAIT_EXIT_CODE: &str = "wait_exit_code";
/// The kind of a harness-only property's verdict.
pub const HARNESS_ONLY: &str = "harness-only";
/// The verdict of a harness-only property. It is never `agree`: no model predicted it.
pub const NOT_MODELLED: &str = "not_modelled";

pub const VERDICTS: [&str; 5] = [
    "agree",
    "reproduced",
    "discrepancy",
    "not_observable",
    "not_exercised",
];

/// `chronos-differential/2`'s verdicts: `/1`'s and `not_modelled`, a harness-only property observed against the
/// documentation (ADR-0053 §4.4). It is never `agree` and never counts as a discrepancy.
pub const VERDICTS_2: [&str; 6] = [
    "agree",
    "reproduced",
    "discrepancy",
    "not_observable",
    "not_exercised",
    NOT_MODELLED,
];

/// Each report's limitations are written for the system it is about.
const TITLE: &str = "{title}";

fn limitations<'a>(lines: impl Iterator<Item = &'a &'static str>, title: &str) -> Json {
    Json::Array(lines.map(|l| Json::str(l.replace(TITLE, title))).collect())
}

pub const PREDICTION_LIMITATIONS: [&str; 4] = [
    "A prediction is the set of what finite seeded runs of a model produced: simulated results, not a proof and not \
     a measurement.",
    "The sweep varies the seed only; the scenario's own jitter and loss apply to every run.",
    target::JOB_OUTCOME,
    "The model is a reading of {title}'s source at the named revision, not its code (ADR-0047).",
];

pub const DIFFERENTIAL_LIMITATIONS: [&str; 4] = [
    "Each verdict compares one observed run with the set a finite model sweep produced; agreement is not a proof.",
    "Observed runs are implementation tests of {title} on one host, not production observations or benchmarks.",
    "A property the harness could not see is not_observable, never a pass.",
    "A discrepancy is a reason to triage (ADR-0052 §7): model error, harness error, under-specified prediction, or \
     a real defect; it is not by itself a finding about {title}.",
];

/// `chronos-differential/2` adds these to [`DIFFERENTIAL_LIMITATIONS`].
pub const DIFFERENTIAL_2_LIMITATIONS: [&str; 2] = [
    "A not_modelled verdict compares a harness-only property with {title}'s documentation, not with the model: \
     the model says nothing about it, and its pass is not agreement.",
    "The predicted exit-code of a job is derived from each predicted outcome as cmesh wait reports it: 0 when every \
     task succeeded, 2 when the job finished otherwise; an outcome with a task pending or running predicts none.",
];

/// A job's letters in an outcome such as `1:SSF 2:CC`.
fn letters_of(outcome: &str, job: u64) -> Option<&str> {
    outcome.split(' ').find_map(|part| {
        let (j, letters) = part.split_once(':')?;
        (j.parse::<u64>().ok()? == job).then_some(letters)
    })
}

/// One model run of a sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRun {
    pub seed: i64,
    pub outcome: String,
    /// `(id, kind, status)` of every check.
    pub checks: Vec<(String, String, String)>,
    /// Every integer measurement, by name.
    pub measurements: Vec<(String, i128)>,
}

impl ModelRun {
    pub fn of(report: &InvariantReport, outcome: String) -> ModelRun {
        let checks = report
            .checks
            .iter()
            .map(|c| (c.id.to_string(), c.kind.to_string(), c.status().to_string()))
            .collect();
        let measurements = match report.extra.as_ref().map(|e| &e.measurements) {
            Some(Json::Object(fields)) => fields
                .iter()
                .filter_map(|(k, v)| v.as_int().map(|n| (k.clone(), n)))
                .collect(),
            _ => Vec::new(),
        };
        ModelRun {
            seed: report.seed,
            outcome,
            checks,
            measurements,
        }
    }
}

/// What a sweep said of one property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredictedProperty {
    pub id: String,
    pub kind: String,
    pub pass: u64,
    pub fail: u64,
    pub not_exercised: u64,
}

impl PredictedProperty {
    /// `holds` (passed in every run that exercised it), `fails`, `varies`, or `not_exercised` (never exercised).
    pub fn predicted(&self) -> &'static str {
        match (self.pass, self.fail) {
            (0, 0) => "not_exercised",
            (_, 0) => "holds",
            (0, _) => "fails",
            _ => "varies",
        }
    }

    fn summary(&self) -> String {
        format!(
            "{} ({} pass, {} fail, {} not exercised)",
            self.predicted(),
            self.pass,
            self.fail,
            self.not_exercised
        )
    }
}

/// A prediction, as written and as read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prediction {
    pub name: String,
    pub model: String,
    pub model_source: String,
    /// The revision the model was read from; an observation must name the same one.
    pub system_revision: String,
    pub scenario_file: String,
    pub scenario_sha256: String,
    pub seed_from: i64,
    pub seed_to: i64,
    /// Each distinct outcome and the runs that ended in it, most frequent first.
    pub outcomes: Vec<(String, u64)>,
    pub properties: Vec<PredictedProperty>,
    /// `(name, min, max)` of every measurement.
    pub measurements: Vec<(String, i128, i128)>,
    /// The declared widening, when `predict` ran with a sweep file (ADR-0055); `None` for a sweep of seeds alone,
    /// whose JSON is then exactly as before.
    pub swept: Option<Swept>,
}

/// A widening of a prediction's sweep by a reviewed `chronos-sweep/1` file (ADR-0055).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swept {
    /// The sweep file's name, without a directory, and its SHA-256.
    pub file: String,
    pub sha256: String,
    pub decision: String,
    pub reason: String,
    /// The fault moved, as the scenario writes it.
    pub fault: Json,
    pub offsets: Vec<i64>,
    /// What each offset alone predicted, so the widening is not folded away.
    pub by_offset: Vec<OffsetPrediction>,
}

/// The runs of one offset of a swept prediction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffsetPrediction {
    pub offset: i64,
    pub runs: u64,
    pub outcomes: Vec<(String, u64)>,
    /// `(id, pass, fail, not_exercised)`.
    pub properties: Vec<(String, u64, u64, u64)>,
    pub measurements: Vec<(String, i128, i128)>,
}

/// What varies in a sweep of seeds alone, and in one widened by a sweep file.
pub const VARIED_SEED: &str = "seed";
pub const VARIED_SWEPT: &str = "seed,fault-offset";

pub const SWEPT_LIMITATION: &str =
    "The sweep varies the seed and moves one fault by the offsets its reviewed \
     sweep file declares (ADR-0055); every other value is as the scenario writes it.";

impl OffsetPrediction {
    /// The offset's own aggregate.
    pub fn of(offset: i64, prediction: &Prediction) -> OffsetPrediction {
        OffsetPrediction {
            offset,
            runs: prediction.runs(),
            outcomes: prediction.outcomes.clone(),
            properties: prediction
                .properties
                .iter()
                .map(|p| (p.id.clone(), p.pass, p.fail, p.not_exercised))
                .collect(),
            measurements: prediction.measurements.clone(),
        }
    }

    fn to_json(&self) -> Json {
        Json::object([
            ("offset", Json::int(self.offset)),
            ("runs", Json::int(self.runs)),
            ("outcomes", outcomes_json(&self.outcomes)),
            (
                "properties",
                Json::Array(
                    self.properties
                        .iter()
                        .map(|(id, pass, fail, ne)| {
                            Json::object([
                                ("id", Json::str(id)),
                                ("pass", Json::int(*pass)),
                                ("fail", Json::int(*fail)),
                                ("not_exercised", Json::int(*ne)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("measurements", measurements_json(&self.measurements)),
        ])
    }
}

fn outcomes_json(outcomes: &[(String, u64)]) -> Json {
    Json::Array(
        outcomes
            .iter()
            .map(|(o, n)| Json::object([("outcome", Json::str(o)), ("runs", Json::int(*n))]))
            .collect(),
    )
}

fn measurements_json(measurements: &[(String, i128, i128)]) -> Json {
    Json::Array(
        measurements
            .iter()
            .map(|(name, min, max)| {
                Json::object([
                    ("name", Json::str(name)),
                    ("min", Json::int(*min)),
                    ("max", Json::int(*max)),
                ])
            })
            .collect(),
    )
}

/// Whether this is a whole Git object name: 40 hex digits, or 64 in a repository that uses SHA-256 (ADR-0073).
fn is_revision(text: &str) -> bool {
    hex(text, 40) || hex(text, 64)
}

/// The whole revision in a model source such as `computemesh@<40 hex> (v1.2.1)`.
pub fn revision_of(model_source: &str) -> Result<String> {
    let after = model_source.split_once('@').map(|(_, r)| r).unwrap_or("");
    let revision: String = after.chars().take_while(char::is_ascii_hexdigit).collect();
    if !is_revision(&revision) {
        return argument(format!(
            "The model source {model_source:?} does not name a 40-hex or 64-hex revision"
        ));
    }
    Ok(revision)
}

fn hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

fn ident(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        && !text.starts_with('.')
}

impl Prediction {
    /// Aggregates a sweep's runs. `runs` must not be empty.
    pub fn of(
        name: &str,
        model: &str,
        model_source: &str,
        scenario_file: &str,
        scenario_sha256: &str,
        runs: &[ModelRun],
    ) -> Result<Prediction> {
        let Some(first) = runs.first() else {
            return argument("A prediction needs at least one run");
        };
        let mut outcomes: BTreeMap<String, u64> = BTreeMap::new();
        for run in runs {
            *outcomes.entry(run.outcome.clone()).or_default() += 1;
        }
        let mut outcomes: Vec<(String, u64)> = outcomes.into_iter().collect();
        outcomes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut properties: Vec<PredictedProperty> = first
            .checks
            .iter()
            .map(|(id, kind, _)| PredictedProperty {
                id: id.clone(),
                kind: kind.clone(),
                pass: 0,
                fail: 0,
                not_exercised: 0,
            })
            .collect();
        for run in runs {
            for (id, _, status) in &run.checks {
                let Some(p) = properties.iter_mut().find(|p| &p.id == id) else {
                    return argument(format!(
                        "Run seed {} has a check {id} the first lacks",
                        run.seed
                    ));
                };
                match status.as_str() {
                    "pass" => p.pass += 1,
                    "fail" => p.fail += 1,
                    _ => p.not_exercised += 1,
                }
            }
        }
        // Every measurement any run took, in the order first seen: one only some runs take (`wait_exit_code`) is
        // the range of those runs.
        let mut measurements: Vec<(String, i128, i128)> = Vec::new();
        for run in runs {
            for (name, v) in &run.measurements {
                match measurements.iter_mut().find(|m| &m.0 == name) {
                    Some(m) => {
                        m.1 = m.1.min(*v);
                        m.2 = m.2.max(*v);
                    }
                    None => measurements.push((name.clone(), *v, *v)),
                }
            }
        }
        Ok(Prediction {
            name: name.to_string(),
            model: model.to_string(),
            model_source: model_source.to_string(),
            system_revision: revision_of(model_source)?,
            scenario_file: scenario_file.to_string(),
            scenario_sha256: scenario_sha256.to_string(),
            seed_from: runs.iter().map(|r| r.seed).min().unwrap_or(first.seed),
            seed_to: runs.iter().map(|r| r.seed).max().unwrap_or(first.seed),
            outcomes,
            properties,
            measurements,
            swept: None,
        })
    }

    pub fn runs(&self) -> u64 {
        self.outcomes.iter().map(|(_, n)| n).sum()
    }

    pub fn property(&self, id: &str) -> Option<&PredictedProperty> {
        self.properties.iter().find(|p| p.id == id)
    }

    pub fn to_json(&self) -> Json {
        let outcome_is = target::ALL
            .of_model(&self.model)
            .map_or(target::JOB_OUTCOME, |t| t.outcome_is());
        Json::object([
            ("schema", Json::str(PREDICTION)),
            ("evidence_class", Json::str(PREDICTED_CLASS)),
            ("name", Json::str(&self.name)),
            ("model", Json::str(&self.model)),
            ("model_source", Json::str(&self.model_source)),
            ("system_revision", Json::str(&self.system_revision)),
            (
                "scenario",
                Json::object([
                    ("file", Json::str(&self.scenario_file)),
                    ("sha256", Json::str(&self.scenario_sha256)),
                ]),
            ),
            ("sweep", self.sweep_json()),
            ("outcomes", outcomes_json(&self.outcomes)),
            (
                "properties",
                Json::Array(
                    self.properties
                        .iter()
                        .map(|p| {
                            Json::object([
                                ("id", Json::str(&p.id)),
                                ("kind", Json::str(&p.kind)),
                                ("predicted", Json::str(p.predicted())),
                                ("pass", Json::int(p.pass)),
                                ("fail", Json::int(p.fail)),
                                ("not_exercised", Json::int(p.not_exercised)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("measurements", measurements_json(&self.measurements)),
            (
                "limitations",
                limitations(
                    PREDICTION_LIMITATIONS.iter().map(|s| {
                        if self.swept.is_some() && s.starts_with("The sweep varies the seed only") {
                            &SWEPT_LIMITATION
                        } else if *s == target::JOB_OUTCOME {
                            &outcome_is
                        } else {
                            s
                        }
                    }),
                    // A prediction is only made from the scenario of a target, so its model has one.
                    target::ALL
                        .of_model(&self.model)
                        .map_or(self.model.as_str(), |t| t.title()),
                ),
            ),
        ])
    }

    fn sweep_json(&self) -> Json {
        let mut fields = vec![
            ("seed_from", Json::int(self.seed_from)),
            ("seed_to", Json::int(self.seed_to)),
            ("runs", Json::int(self.runs())),
        ];
        match &self.swept {
            None => fields.push(("varied", Json::str(VARIED_SEED))),
            Some(swept) => {
                fields.push(("varied", Json::str(VARIED_SWEPT)));
                fields.push((
                    "sweep_file",
                    Json::object([
                        ("file", Json::str(&swept.file)),
                        ("sha256", Json::str(&swept.sha256)),
                    ]),
                ));
                fields.push(("decision", Json::str(&swept.decision)));
                fields.push(("reason", Json::str(&swept.reason)));
                fields.push(("fault", swept.fault.clone()));
                fields.push((
                    "offsets",
                    Json::Array(swept.offsets.iter().map(|o| Json::int(*o)).collect()),
                ));
                fields.push((
                    "by_offset",
                    Json::Array(
                        swept
                            .by_offset
                            .iter()
                            .map(OffsetPrediction::to_json)
                            .collect(),
                    ),
                ));
            }
        }
        Json::Object(
            fields
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }

    /// Reads a prediction back, strictly: every key, every type, and the consistency of its counts.
    pub fn parse(text: &str) -> Result<Prediction> {
        let json = Json::parse(text)?;
        let top = Fields::of(
            &json,
            "a prediction",
            &[
                "schema",
                "evidence_class",
                "name",
                "model",
                "model_source",
                "system_revision",
                "scenario",
                "sweep",
                "outcomes",
                "properties",
                "measurements",
                "limitations",
            ],
        )?;
        top.konst("schema", PREDICTION)?;
        top.konst("evidence_class", PREDICTED_CLASS)?;
        let model_source = top.string("model_source")?;
        let system_revision = top.string("system_revision")?;
        if revision_of(&model_source)? != system_revision {
            return argument("The prediction's system_revision is not its model source's revision");
        }
        let scenario = Fields::of(top.get("scenario")?, "scenario", &["file", "sha256"])?;
        let scenario_sha256 = scenario.string("sha256")?;
        if !hex(&scenario_sha256, 64) {
            return argument("scenario.sha256 is not a SHA-256");
        }
        let sweep = Fields::of(
            top.get("sweep")?,
            "sweep",
            &[
                "seed_from",
                "seed_to",
                "runs",
                "varied",
                "sweep_file",
                "decision",
                "reason",
                "fault",
                "offsets",
                "by_offset",
            ],
        )?;
        let swept_keys = [
            "sweep_file",
            "decision",
            "reason",
            "fault",
            "offsets",
            "by_offset",
        ];
        let is_swept = match sweep.string("varied")?.as_str() {
            VARIED_SEED => {
                if let Some(key) = swept_keys.iter().find(|k| sweep.opt(k).is_some()) {
                    return argument(format!("A sweep of seeds alone has no {key}"));
                }
                false
            }
            VARIED_SWEPT => true,
            other => {
                return argument(format!(
                    "sweep.varied must be {VARIED_SEED} or {VARIED_SWEPT}, not {other}"
                ))
            }
        };
        let mut outcomes = Vec::new();
        for o in top.array("outcomes")? {
            let o = Fields::of(o, "an outcome", &["outcome", "runs"])?;
            outcomes.push((o.string("outcome")?, o.count("runs")?));
        }
        let runs = sweep.count("runs")?;
        if runs == 0 || outcomes.iter().map(|(_, n)| n).sum::<u64>() != runs {
            return argument("The prediction's outcomes do not add up to its runs");
        }
        let mut properties = Vec::new();
        for p in top.array("properties")? {
            let f = Fields::of(
                p,
                "a property",
                &["id", "kind", "predicted", "pass", "fail", "not_exercised"],
            )?;
            let property = PredictedProperty {
                id: f.string("id")?,
                kind: f.string("kind")?,
                pass: f.count("pass")?,
                fail: f.count("fail")?,
                not_exercised: f.count("not_exercised")?,
            };
            if property.pass + property.fail + property.not_exercised != runs
                || f.string("predicted")? != property.predicted()
                || !["invariant", "hypothesis"].contains(&property.kind.as_str())
                || properties
                    .iter()
                    .any(|q: &PredictedProperty| q.id == property.id)
            {
                return argument(format!("The property {} is inconsistent", property.id));
            }
            properties.push(property);
        }
        let mut measurements = Vec::new();
        for m in top.array("measurements")? {
            let f = Fields::of(m, "a measurement", &["name", "min", "max"])?;
            let (min, max) = (f.integer("min")?, f.integer("max")?);
            if min > max {
                return argument("A measurement's min exceeds its max");
            }
            measurements.push((f.string("name")?, min, max));
        }
        let swept = if is_swept {
            Some(parse_swept(&sweep, runs, &properties)?)
        } else {
            None
        };
        Ok(Prediction {
            name: top.string("name")?,
            model: top.string("model")?,
            model_source,
            system_revision,
            scenario_file: scenario.string("file")?,
            scenario_sha256,
            seed_from: sweep.integer("seed_from")? as i64,
            seed_to: sweep.integer("seed_to")? as i64,
            outcomes,
            properties,
            measurements,
            swept,
        })
    }
}

/// A swept prediction's record, read strictly: the offsets add up to the whole, property by property.
fn parse_swept(sweep: &Fields, runs: u64, properties: &[PredictedProperty]) -> Result<Swept> {
    let file = Fields::of(
        sweep.get("sweep_file")?,
        "sweep.sweep_file",
        &["file", "sha256"],
    )?;
    let sha256 = file.string("sha256")?;
    if !hex(&sha256, 64) {
        return argument("sweep.sweep_file.sha256 is not a SHA-256");
    }
    let fault = sweep.get("fault")?.clone();
    if !matches!(fault, Json::Object(_)) {
        return argument("sweep.fault is not an object");
    }
    let mut offsets = Vec::new();
    for o in sweep.array("offsets")? {
        let Some(o) = o.as_int() else {
            return argument("sweep.offsets holds a value that is not an integer");
        };
        offsets.push(o as i64);
    }
    let mut by_offset = Vec::new();
    for entry in sweep.array("by_offset")? {
        let f = Fields::of(
            entry,
            "a sweep offset",
            &["offset", "runs", "outcomes", "properties", "measurements"],
        )?;
        let mut outcomes = Vec::new();
        for o in f.array("outcomes")? {
            let o = Fields::of(o, "an outcome", &["outcome", "runs"])?;
            outcomes.push((o.string("outcome")?, o.count("runs")?));
        }
        let mut props = Vec::new();
        for p in f.array("properties")? {
            let p = Fields::of(
                p,
                "an offset's property",
                &["id", "pass", "fail", "not_exercised"],
            )?;
            props.push((
                p.string("id")?,
                p.count("pass")?,
                p.count("fail")?,
                p.count("not_exercised")?,
            ));
        }
        let mut measurements = Vec::new();
        for m in f.array("measurements")? {
            let m = Fields::of(m, "a measurement", &["name", "min", "max"])?;
            measurements.push((m.string("name")?, m.integer("min")?, m.integer("max")?));
        }
        by_offset.push(OffsetPrediction {
            offset: f.integer("offset")? as i64,
            runs: f.count("runs")?,
            outcomes,
            properties: props,
            measurements,
        });
    }
    let listed: Vec<i64> = by_offset.iter().map(|o| o.offset).collect();
    if listed != offsets || offsets.len() < 2 || !offsets.contains(&0) {
        return argument("sweep.by_offset does not match sweep.offsets, or the offsets lack 0");
    }
    if by_offset.iter().map(|o| o.runs).sum::<u64>() != runs {
        return argument("The swept prediction's offsets do not add up to its runs");
    }
    for p in properties {
        let mut sums = (0, 0, 0);
        for o in &by_offset {
            let Some((_, pass, fail, ne)) = o.properties.iter().find(|q| q.0 == p.id) else {
                return argument(format!("An offset lacks the property {}", p.id));
            };
            sums = (sums.0 + pass, sums.1 + fail, sums.2 + ne);
        }
        if sums != (p.pass, p.fail, p.not_exercised) {
            return argument(format!(
                "The offsets of the property {} do not add up to its counts",
                p.id
            ));
        }
    }
    Ok(Swept {
        file: file.string("file")?,
        sha256,
        decision: sweep.string("decision")?,
        reason: sweep.string("reason")?,
        fault,
        offsets,
        by_offset,
    })
}

/// An object's fields, read strictly: no key outside `allowed`, and typed accessors with explicit refusals.
struct Fields<'a> {
    what: &'a str,
    fields: &'a [(String, Json)],
}

impl<'a> Fields<'a> {
    fn of(json: &'a Json, what: &'a str, allowed: &[&str]) -> Result<Fields<'a>> {
        let Json::Object(fields) = json else {
            return argument(format!("{what} is not an object"));
        };
        for (key, _) in fields {
            if !allowed.contains(&key.as_str()) {
                return argument(format!("Unknown key {key} in {what}"));
            }
        }
        Ok(Fields { what, fields })
    }

    fn opt(&self, key: &str) -> Option<&'a Json> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn get(&self, key: &str) -> Result<&'a Json> {
        self.opt(key)
            .ok_or_else(|| crate::error::Error::Argument(format!("{} lacks {key}", self.what)))
    }

    fn string(&self, key: &str) -> Result<String> {
        match self.get(key)? {
            Json::Str(s) if !s.is_empty() => Ok(s.clone()),
            _ => argument(format!("{}.{key} is not a non-empty string", self.what)),
        }
    }

    fn konst(&self, key: &str, value: &str) -> Result<()> {
        if self.get(key)?.as_str() != Some(value) {
            return argument(format!("{}.{key} must be {value}", self.what));
        }
        Ok(())
    }

    fn integer(&self, key: &str) -> Result<i128> {
        self.get(key)?.as_int().ok_or_else(|| {
            crate::error::Error::Argument(format!("{}.{key} is not an integer", self.what))
        })
    }

    fn count(&self, key: &str) -> Result<u64> {
        match self.integer(key)? {
            n if (0..=i128::from(u32::MAX)).contains(&n) => Ok(n as u64),
            _ => argument(format!("{}.{key} is not a count", self.what)),
        }
    }

    fn array(&self, key: &str) -> Result<&'a [Json]> {
        self.get(key)?.as_array().ok_or_else(|| {
            crate::error::Error::Argument(format!("{}.{key} is not an array", self.what))
        })
    }
}

/// What a harness saw of one property in one run.
pub const OBSERVED_STATUSES: [&str; 4] = ["pass", "fail", "not_observable", "not_exercised"];

/// One observed run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedRun {
    pub run: u64,
    /// `None` when the harness could not see the final statuses.
    pub outcome: Option<String>,
    pub properties: Vec<(String, String)>,
    pub measurements: Vec<(String, i128)>,
    /// `/2` only: `(job, exit status of cmesh wait)`, `None` when the harness could not see it.
    pub exit_codes: Vec<(u64, Option<i64>)>,
    /// `/2` only: properties the model does not cover, observed against the documentation.
    pub harness_only: Vec<HarnessOnly>,
}

/// A property only the harness checks (ADR-0053 §4.4), such as s7: what the documentation says and what was seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessOnly {
    pub id: String,
    /// Where the documentation states the behaviour, and what it states.
    pub documented: String,
    /// One of [`OBSERVED_STATUSES`].
    pub observed: String,
}

/// An observation file, read strictly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    /// 1 or 2: the schema the file named.
    pub version: u8,
    /// [`observed_class`] of the system, or [`FIXTURE_CLASS`].
    pub evidence_class: String,
    pub name: String,
    pub system: String,
    pub system_revision: String,
    pub harness: String,
    pub harness_revision: String,
    pub scenario_file: String,
    pub scenario_sha256: String,
    pub time_mapping: String,
    pub injected: Vec<String>,
    /// `/1` only: the ids of the properties that are the harness's own, as the recorded rc.4 to rc.9 observations
    /// declare them. New observations use `/2`, where each run also says what the documentation states.
    pub harness_only: Vec<String>,
    pub runs: Vec<ObservedRun>,
}

impl Observation {
    /// Reads an observation of a real system this build has a model of.
    pub fn parse(text: &str) -> Result<Observation> {
        Observation::parse_among(text, target::ALL)
    }

    /// Reads an observation of one of these targets.
    pub fn parse_among(text: &str, targets: Targets) -> Result<Observation> {
        let json = Json::parse(text)?;
        let top = Fields::of(
            &json,
            "an observation",
            &[
                "schema",
                "evidence_class",
                "name",
                "system",
                "harness",
                "scenario",
                "time_mapping",
                "injected",
                "runs",
                "volatile",
                "harness_only",
            ],
        )?;
        let version = match top.get("schema")?.as_str() {
            Some(OBSERVATION) => 1,
            Some(OBSERVATION_2) => 2,
            _ => {
                return argument(format!(
                    "an observation.schema must be {OBSERVATION} or {OBSERVATION_2}"
                ))
            }
        };
        let system = Fields::of(top.get("system")?, "system", &["name", "revision"])?;
        let system_name = system.string("name")?;
        let Some(observed) = targets.observed(&system_name) else {
            let known: Vec<&str> = targets.observable().map(|t| t.name()).collect();
            return argument(format!(
                "system.name must be {}, not {system_name}",
                known.join(" or ")
            ));
        };
        let evidence_class = top.string("evidence_class")?;
        let class = observed_class(observed);
        if evidence_class != class && evidence_class != FIXTURE_CLASS {
            return argument(format!(
                "an observation's evidence_class is {class:?} or {FIXTURE_CLASS:?}"
            ));
        }
        let name = top.string("name")?;
        if !ident(&name) {
            return argument(format!(
                "The observation's name {name:?} is not a plain identifier"
            ));
        }
        let system_revision = system.string("revision")?;
        if !is_revision(&system_revision) {
            return argument("system.revision is not a 40-hex or 64-hex revision");
        }
        let harness = Fields::of(top.get("harness")?, "harness", &["name", "revision"])?;
        let scenario = Fields::of(top.get("scenario")?, "scenario", &["file", "sha256"])?;
        let scenario_sha256 = scenario.string("sha256")?;
        if !hex(&scenario_sha256, 64) {
            return argument("scenario.sha256 is not a SHA-256");
        }
        let mut injected = Vec::new();
        for item in top.array("injected")? {
            match item {
                Json::Str(s) if !s.is_empty() => injected.push(s.clone()),
                _ => return argument("injected holds only non-empty strings"),
            }
        }
        let mut harness_only: Vec<String> = Vec::new();
        if top.opt("harness_only").is_some() {
            if version != 1 {
                return argument(format!(
                    "{OBSERVATION_2} gives harness_only in each run, not in the observation"
                ));
            }
            for item in top.array("harness_only")? {
                match item {
                    Json::Str(s) if ident(s) && !harness_only.contains(s) => {
                        harness_only.push(s.clone())
                    }
                    _ => return argument("harness_only holds distinct plain property ids"),
                }
            }
        }
        if let Some(v) = top.opt("volatile") {
            if !matches!(v, Json::Object(_)) {
                return argument("volatile is not an object");
            }
        }
        let mut runs: Vec<ObservedRun> = Vec::new();
        for r in top.array("runs")? {
            let keys: &[&str] = if version == 1 {
                &["run", "outcome", "properties", "measurements"]
            } else {
                &[
                    "run",
                    "outcome",
                    "properties",
                    "measurements",
                    "exit_codes",
                    "harness_only",
                ]
            };
            let f = Fields::of(r, "a run", keys)?;
            let run = f.count("run")?;
            if run == 0 || runs.iter().any(|o| o.run == run) {
                return argument(format!("Run {run} is not a unique number from 1"));
            }
            let outcome = match f.get("outcome")? {
                Json::Null => None,
                Json::Str(s) if !s.is_empty() => Some(s.clone()),
                _ => return argument(format!("Run {run}'s outcome is neither a string nor null")),
            };
            let Json::Object(props) = f.get("properties")? else {
                return argument(format!("Run {run}'s properties are not an object"));
            };
            let mut properties = Vec::new();
            for (id, status) in props {
                match status.as_str() {
                    Some(s) if OBSERVED_STATUSES.contains(&s) => {
                        properties.push((id.clone(), s.to_string()))
                    }
                    _ => {
                        return argument(format!(
                            "Run {run}'s property {id} is not one of {}",
                            OBSERVED_STATUSES.join(", ")
                        ))
                    }
                }
            }
            let Json::Object(ms) = f.get("measurements")? else {
                return argument(format!("Run {run}'s measurements are not an object"));
            };
            let mut measurements = Vec::new();
            for (m, v) in ms {
                if m.ends_with("_ticks") {
                    return argument(format!(
                        "Run {run}'s measurement {m} is in simulated ticks; only counts are compared with real runs (ADR-0052 §6)"
                    ));
                }
                match v.as_int() {
                    Some(n) if n >= 0 => measurements.push((m.clone(), n)),
                    _ => return argument(format!("Run {run}'s measurement {m} is not a count")),
                }
            }
            let (mut exit_codes, mut harness_only) = (Vec::new(), Vec::new());
            if version == 2 {
                let Json::Object(codes) = f.get("exit_codes")? else {
                    return argument(format!("Run {run}'s exit_codes are not an object"));
                };
                if !codes.is_empty() && observed.exit_code_of().is_none() {
                    return argument(format!(
                        "Run {run} has exit_codes, but no exit code of {} is modelled",
                        observed.title()
                    ));
                }
                for (job, code) in codes {
                    let job = match job.parse::<u64>() {
                        Ok(j) if j > 0 && j.to_string() == *job => j,
                        _ => {
                            return argument(format!(
                                "Run {run}'s exit_codes key {job:?} is not a job number"
                            ))
                        }
                    };
                    let code = match code {
                        Json::Null => None,
                        c => match c.as_int() {
                            Some(n) if (0..=255).contains(&n) => Some(n as i64),
                            _ => {
                                return argument(format!(
                                    "Run {run}'s exit code of job {job} is neither 0..=255 nor null"
                                ))
                            }
                        },
                    };
                    exit_codes.push((job, code));
                }
                let Json::Object(only) = f.get("harness_only")? else {
                    return argument(format!("Run {run}'s harness_only is not an object"));
                };
                for (id, entry) in only {
                    if !ident(id) || properties.iter().any(|(p, _)| p == id) {
                        return argument(format!(
                            "Run {run}'s harness-only property {id:?} is not a plain identifier of its own"
                        ));
                    }
                    let e = Fields::of(
                        entry,
                        "a harness-only property",
                        &["documented", "observed"],
                    )?;
                    let observed = e.string("observed")?;
                    if !OBSERVED_STATUSES.contains(&observed.as_str()) {
                        return argument(format!(
                            "Run {run}'s harness-only property {id} is not one of {}",
                            OBSERVED_STATUSES.join(", ")
                        ));
                    }
                    harness_only.push(HarnessOnly {
                        id: id.clone(),
                        documented: e.string("documented")?,
                        observed,
                    });
                }
            }
            runs.push(ObservedRun {
                run,
                outcome,
                properties,
                measurements,
                exit_codes,
                harness_only,
            });
        }
        if runs.is_empty() {
            return argument("An observation holds at least one run");
        }
        Ok(Observation {
            version,
            evidence_class,
            name,
            system: system_name,
            system_revision,
            harness: harness.string("name")?,
            harness_revision: harness.string("revision")?,
            scenario_file: scenario.string("file")?,
            scenario_sha256,
            time_mapping: top.string("time_mapping")?,
            injected,
            harness_only,
            runs,
        })
    }
}

/// One verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub observation: String,
    pub run: u64,
    pub property: String,
    /// `outcome`, `invariant`, `hypothesis`, `measurement`, `exit-code` or `harness-only`.
    pub kind: String,
    pub predicted: String,
    pub observed: String,
    pub verdict: &'static str,
}

/// A property's verdict (ADR-0052 §3): a status the model produced in some run agrees (a pass) or is reproduced (a
/// failure); one it never produced is a discrepancy.
pub fn property_verdict(predicted: &PredictedProperty, observed: &str) -> &'static str {
    match observed {
        "pass" if predicted.pass > 0 => "agree",
        "fail" if predicted.fail > 0 => "reproduced",
        "pass" | "fail" => "discrepancy",
        "not_observable" => "not_observable",
        _ => "not_exercised",
    }
}

/// Something the prediction names and a run does not show (ADR-0074). No verdict of [`compare`] is about a measurement
/// that is missing, and `not_observable` says the same of a check that was lost as of one that can never be seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unseen {
    pub what: String,
    pub measurement: bool,
    /// A check that the model failed in at least one run.
    pub failure: bool,
}

/// A measurement that a run can be asked for. No observation may hold one in ticks, and the code of `wait` is asked for
/// as [`EXIT_CODE`].
fn is_asked(measurement: &str) -> bool {
    !measurement.ends_with("_ticks") && measurement != WAIT_EXIT_CODE
}

/// The jobs for which this outcome has an exit code.
fn with_exit_code(system: &dyn Target, outcome: &str) -> Vec<u64> {
    let Some(code) = system.exit_code_of() else {
        return Vec::new();
    };
    let jobs = outcome.split(' ').filter_map(|part| part.split_once(':'));
    let ended = jobs.filter(|(_, letters)| code(letters).is_some());
    ended.filter_map(|(job, _)| job.parse().ok()).collect()
}

/// Whether [`unseen`] can name this for some run.
pub fn can_be_unseen(prediction: &Prediction, what: &str) -> Result<bool> {
    let system = predicted_system(prediction, target::ALL)?;
    if what == EXIT_CODE {
        let coded = |(o, _): &(String, u64)| !with_exit_code(system, o).is_empty();
        return Ok(prediction.outcomes.iter().any(coded));
    }
    let mut measurements = prediction.measurements.iter();
    Ok(prediction.property(what).is_some()
        || measurements.any(|(name, _, _)| name == what && is_asked(name)))
}

/// What nobody saw in this run, without its outcome. A check that no run of the model judged is there too: a real run
/// could fail it. An exit code is missing if the run's own outcome says that the job ended.
pub fn unseen(prediction: &Prediction, run: &ObservedRun) -> Result<Vec<Unseen>> {
    let system = predicted_system(prediction, target::ALL)?;
    let status = |id: &str| {
        let found = run.properties.iter().find(|(p, _)| p == id);
        found.map(|(_, s)| s.as_str()).unwrap_or("not_observable")
    };
    let mut all = Vec::new();
    for p in prediction.properties.iter().filter(|p| p.id != EXIT_CODE) {
        if status(&p.id) == "not_observable" {
            all.push(Unseen {
                what: p.id.clone(),
                measurement: false,
                failure: p.fail > 0,
            });
        }
    }
    let code_is_shown = |job: &u64| run.exit_codes.iter().any(|(j, c)| j == job && c.is_some());
    let ended = with_exit_code(system, run.outcome.as_deref().unwrap_or(""));
    let in_another_way = run.exit_codes.is_empty()
        && (status(EXIT_CODE) != "not_observable"
            || run.measurements.iter().any(|(m, _)| m == WAIT_EXIT_CODE));
    if !in_another_way && !ended.iter().all(code_is_shown) {
        all.push(Unseen {
            what: EXIT_CODE.to_string(),
            measurement: false,
            failure: false,
        });
    }
    for (name, _, _) in &prediction.measurements {
        if is_asked(name) && !run.measurements.iter().any(|(n, _)| n == name) {
            all.push(Unseen {
                what: name.clone(),
                measurement: true,
                failure: false,
            });
        }
    }
    Ok(all)
}

/// The comparison of one prediction with one or more observations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Differential {
    /// 2 when any observation compared was `/2`, else 1: the report's schema.
    pub version: u8,
    /// The system compared, as sentences name it.
    pub title: &'static str,
    pub verdicts: Vec<Verdict>,
}

/// Compares, after refusing what cannot be compared: a different revision or scenario, a property or measurement the
/// prediction does not know, or two observations with one name.
pub fn compare(prediction: &Prediction, observations: &[Observation]) -> Result<Differential> {
    compare_among(prediction, observations, target::ALL)
}

/// The real system a prediction is about.
pub fn predicted_system(prediction: &Prediction, targets: Targets) -> Result<&'static dyn Target> {
    match targets.of_model(&prediction.model) {
        Some(system) if system.observable() => Ok(system),
        _ => argument(format!(
            "The prediction's model {} is no model of a real system this build knows",
            prediction.model
        )),
    }
}

/// [`compare`] for the systems of these targets.
pub fn compare_among(
    prediction: &Prediction,
    observations: &[Observation],
    targets: Targets,
) -> Result<Differential> {
    let system = predicted_system(prediction, targets)?;
    let mut names = BTreeSet::new();
    let measured: BTreeMap<&str, (i128, i128)> = prediction
        .measurements
        .iter()
        .map(|(n, a, b)| (n.as_str(), (*a, *b)))
        .collect();
    let mut verdicts = Vec::new();
    for observation in observations {
        if !names.insert(observation.name.as_str()) {
            return argument(format!("Two observations are named {}", observation.name));
        }
        if observation.system != system.name() {
            return argument(format!(
                "The observation {} ran {}, but the prediction models {}",
                observation.name,
                observation.system,
                system.name()
            ));
        }
        if observation.system_revision != prediction.system_revision {
            return argument(format!(
                "The observation {} ran {} {}, but the prediction models {}: a different revision needs its own model (ADR-0052 §2)",
                observation.name, system.title(), observation.system_revision, prediction.system_revision
            ));
        }
        if observation.scenario_sha256 != prediction.scenario_sha256 {
            return argument(format!(
                "The observation {} realized a scenario other than the prediction's",
                observation.name
            ));
        }
        for run in &observation.runs {
            let mut verdict = |property: &str,
                               kind: &str,
                               predicted: String,
                               observed: String,
                               v: &'static str| {
                verdicts.push(Verdict {
                    observation: observation.name.clone(),
                    run: run.run,
                    property: property.to_string(),
                    kind: kind.to_string(),
                    predicted,
                    observed,
                    verdict: v,
                })
            };
            let outcomes = prediction
                .outcomes
                .iter()
                .map(|(o, _)| o.as_str())
                .collect::<Vec<_>>()
                .join(" | ");
            match &run.outcome {
                None => verdict(OUTCOME, OUTCOME, outcomes, "-".into(), "not_observable"),
                Some(o) => {
                    let v = if prediction.outcomes.iter().any(|(p, _)| p == o) {
                        "agree"
                    } else {
                        "discrepancy"
                    };
                    verdict(OUTCOME, OUTCOME, outcomes, o.clone(), v)
                }
            }
            for (id, status) in &run.properties {
                let declared = observation.harness_only.contains(id);
                match (prediction.property(id).is_some(), declared) {
                    (true, true) => {
                        return argument(format!(
                            "The observation {} declares {id} harness-only, but the prediction predicts it",
                            observation.name
                        ))
                    }
                    (false, false) => {
                        return argument(format!(
                            "The observation {} reports a property {id} the prediction does not know",
                            observation.name
                        ))
                    }
                    (false, true) => verdict(
                        id,
                        HARNESS_ONLY,
                        "not modelled".into(),
                        status.clone(),
                        NOT_MODELLED,
                    ),
                    (true, false) => {}
                }
            }
            for p in &prediction.properties {
                // A `/2` run's exit codes are compared job by job below, so a predicted `exit-code` property is not
                // also reported unseen.
                if p.id == EXIT_CODE && !run.exit_codes.is_empty() {
                    continue;
                }
                let observed = run
                    .properties
                    .iter()
                    .find(|(id, _)| id == &p.id)
                    .map_or("not_observable", |(_, s)| s.as_str());
                verdict(
                    &p.id,
                    &p.kind,
                    p.summary(),
                    observed.to_string(),
                    property_verdict(p, observed),
                );
            }
            let exit_code_of = |letters| system.exit_code_of().and_then(|code| code(letters));
            for (job, code) in &run.exit_codes {
                if !prediction
                    .outcomes
                    .iter()
                    .any(|(o, _)| letters_of(o, *job).is_some())
                {
                    return argument(format!(
                        "The observation {} reports the exit code of a job {job} no predicted outcome has",
                        observation.name
                    ));
                }
                let predicted: BTreeSet<Option<i64>> = prediction
                    .outcomes
                    .iter()
                    .map(|(o, _)| letters_of(o, *job).and_then(exit_code_of))
                    .collect();
                let shown = predicted
                    .iter()
                    .map(|c| c.map_or("unfinished".to_string(), |c| c.to_string()))
                    .collect::<Vec<_>>()
                    .join(" | ");
                let (observed, v) = match code {
                    None => ("-".to_string(), "not_observable"),
                    Some(c) if predicted.contains(&Some(*c)) => (c.to_string(), "agree"),
                    Some(c) => (c.to_string(), "discrepancy"),
                };
                verdict(
                    EXIT_CODE,
                    EXIT_CODE,
                    format!("job {job}: {shown}"),
                    format!("job {job}: {observed}"),
                    v,
                );
            }
            for h in &run.harness_only {
                if prediction.property(&h.id).is_some() {
                    return argument(format!(
                        "The observation {} calls {} harness-only, but the model checks it",
                        observation.name, h.id
                    ));
                }
                verdict(
                    &h.id,
                    HARNESS_ONLY,
                    format!("not modelled; documented: {}", h.documented),
                    h.observed.clone(),
                    NOT_MODELLED,
                );
            }
            for (name, value) in &run.measurements {
                let Some((min, max)) = measured.get(name.as_str()) else {
                    return argument(format!(
                        "The observation {} reports a measurement {name} the prediction does not know",
                        observation.name
                    ));
                };
                let v = if (*min..=*max).contains(value) {
                    "agree"
                } else {
                    "discrepancy"
                };
                verdict(
                    name,
                    "measurement",
                    format!("{min}..{max}"),
                    value.to_string(),
                    v,
                );
            }
        }
    }
    let version = observations.iter().map(|o| o.version).max().unwrap_or(1);
    Ok(Differential {
        version,
        title: system.title(),
        verdicts,
    })
}

impl Differential {
    pub fn count(&self, verdict: &str) -> usize {
        self.verdicts
            .iter()
            .filter(|v| v.verdict == verdict)
            .count()
    }

    pub fn discrepancies(&self) -> usize {
        self.count("discrepancy")
    }

    /// The verdicts this report counts: its schema's, and in a `/1` report [`NOT_MODELLED`] too when it occurs.
    pub fn verdict_names(&self) -> &'static [&'static str] {
        if self.version == 2 || self.count(NOT_MODELLED) > 0 {
            &VERDICTS_2
        } else {
            &VERDICTS
        }
    }

    /// Harness-only properties observed to fail: candidates for a documentation divergence (ADR-0053 kind 5), not
    /// discrepancies with the model.
    pub fn harness_only_failures(&self) -> usize {
        self.verdicts
            .iter()
            .filter(|v| v.verdict == NOT_MODELLED && v.observed == "fail")
            .count()
    }

    pub fn table(&self) -> Result<ResultTable> {
        ResultTable::new(
            [
                "observation",
                "run",
                "property",
                "kind",
                "predicted",
                "observed",
                "verdict",
            ]
            .map(String::from)
            .to_vec(),
            self.verdicts
                .iter()
                .map(|v| {
                    vec![
                        v.observation.clone(),
                        v.run.to_string(),
                        v.property.clone(),
                        v.kind.clone(),
                        v.predicted.clone(),
                        v.observed.clone(),
                        v.verdict.to_string(),
                    ]
                })
                .collect(),
        )
    }

    pub fn summary(&self) -> Json {
        Json::Object(
            self.verdict_names()
                .iter()
                .map(|v| (v.to_string(), Json::int(self.count(v) as u64)))
                .collect(),
        )
    }

    pub fn to_json(
        &self,
        prediction: &Prediction,
        prediction_file: (&str, &str),
        observations: &[(Observation, String, String)],
    ) -> Json {
        let v2 = self.version == 2;
        let mut fields = vec![
            (
                "schema",
                Json::str(if v2 { DIFFERENTIAL_2 } else { DIFFERENTIAL }),
            ),
            ("evidence_class", Json::str(COMPARED_CLASS)),
            ("name", Json::str(&prediction.name)),
            ("model", Json::str(&prediction.model)),
            ("model_source", Json::str(&prediction.model_source)),
            ("system_revision", Json::str(&prediction.system_revision)),
            (
                "prediction",
                Json::object([
                    ("file", Json::str(prediction_file.0)),
                    ("sha256", Json::str(prediction_file.1)),
                    ("runs", Json::int(prediction.runs())),
                ]),
            ),
            (
                "observations",
                Json::Array(
                    observations
                        .iter()
                        .map(|(o, file, sha)| {
                            Json::object([
                                ("name", Json::str(&o.name)),
                                ("file", Json::str(file)),
                                ("sha256", Json::str(sha)),
                                ("evidence_class", Json::str(&o.evidence_class)),
                                ("harness", Json::str(&o.harness)),
                                ("harness_revision", Json::str(&o.harness_revision)),
                                ("time_mapping", Json::str(&o.time_mapping)),
                                (
                                    "injected",
                                    Json::Array(o.injected.iter().map(Json::str).collect()),
                                ),
                                ("runs", Json::int(o.runs.len() as u64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("summary", self.summary()),
            ("discrepancies", Json::int(self.discrepancies() as u64)),
        ];
        if v2 {
            fields.push((
                "harness_only_failures",
                Json::int(self.harness_only_failures() as u64),
            ));
        }
        fields.push((
            "verdicts",
            Json::Array(
                self.verdicts
                    .iter()
                    .map(|v| {
                        Json::object([
                            ("observation", Json::str(&v.observation)),
                            ("run", Json::int(v.run)),
                            ("property", Json::str(&v.property)),
                            ("kind", Json::str(&v.kind)),
                            ("predicted", Json::str(&v.predicted)),
                            ("observed", Json::str(&v.observed)),
                            ("verdict", Json::str(v.verdict)),
                        ])
                    })
                    .collect(),
            ),
        ));
        let extra: &[&str] = if v2 { &DIFFERENTIAL_2_LIMITATIONS } else { &[] };
        fields.push((
            "limitations",
            limitations(DIFFERENTIAL_LIMITATIONS.iter().chain(extra), self.title),
        ));
        Json::Object(
            fields
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests;

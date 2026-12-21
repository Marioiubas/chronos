//! `predict SCENARIO DIR [runs=N]` and `compare PREDICTION OBSERVATION... DIR` (ADR-0052, D1): the model sweep and
//! the files. The formats and the verdicts are in [`crate::differential`]. Nothing here opens a socket or starts a
//! process: observations arrive as files.

use super::files;
use super::scenario_run::{self, Model};
use crate::computemesh::scenario as mesh;
use crate::differential::{self, ModelRun, Observation, Prediction};
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::bundle::{Artifact, Bundle, Runs};
use crate::evidence::Json;
use crate::provenance::BuildProvenance;
use std::path::Path;

pub const PREDICTION_KIND: &str = "prediction";
pub const DIFFERENTIAL_KIND: &str = "differential-report";
pub const DIFFERENTIAL_TABLE_KIND: &str = "differential-table";

fn base_name(file: &str) -> String {
    Path::new(file)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn file_json(file: &str, text: &str) -> Json {
    Json::object([
        ("file", Json::str(base_name(file))),
        ("bytes", Json::int(text.len() as u64)),
        ("sha256", Json::str(sha256::hex_digest(text.as_bytes()))),
        ("text", Json::str(text)),
    ])
}

/// The runs `predict` sweeps: `runs=N`, from 1 to [`differential::MAX_RUNS`].
pub fn parse_runs(text: Option<&str>) -> Result<u64> {
    let Some(text) = text else {
        return Ok(differential::DEFAULT_RUNS);
    };
    match text.parse::<u64>() {
        Ok(n) if (1..=differential::MAX_RUNS).contains(&n) => Ok(n),
        _ => Err(Error::Argument(format!(
            "runs must be a whole number from 1 to {}, not {text}",
            differential::MAX_RUNS
        ))),
    }
}

/// The sweep of a ComputeMesh scenario: seeds `seed`, `seed + 1`, ... with everything else as written.
pub fn sweep(scenario: &mesh::CmScenario, runs: u64) -> Result<Vec<ModelRun>> {
    let mut out = Vec::with_capacity(runs as usize);
    for i in 0..runs as i64 {
        let mut s = scenario.clone();
        s.seed = scenario
            .seed
            .checked_add(i)
            .ok_or_else(|| Error::Argument("The seeds of the sweep overflow".into()))?;
        let run = mesh::run(&s)?;
        let outcome = differential::outcome(run.network.trace());
        out.push(ModelRun::of(&run.report, outcome));
    }
    Ok(out)
}

/// `predict SCENARIO DIR [runs=N]`.
pub fn predict(
    file: &str,
    directory: &str,
    runs: u64,
    build: &BuildProvenance,
) -> Result<Vec<String>> {
    predict_as(file, directory, runs, None, build)
}

/// The version `model=NAME` asks `predict` to read a scenario with (ADR-0054): a revision of the model of the same
/// source, so that the prediction keeps the scenario file, and its SHA-256, that the real runs realized.
pub fn model_override(
    name: &str,
    scenario: &mesh::CmScenario,
) -> Result<crate::computemesh::Version> {
    let Some(version) = crate::computemesh::Version::named(name) else {
        return Err(Error::Argument(format!(
            "model= names no ComputeMesh model this build knows: {name}"
        )));
    };
    if version.source() != scenario.version.source() {
        return Err(Error::Argument(format!(
            "model={name} reads {}, but the scenario's model {} reads {}; a different revision needs its own scenario",
            version.source(),
            scenario.version.name(),
            scenario.version.source()
        )));
    }
    Ok(version)
}

/// `predict SCENARIO DIR [runs=N] [model=NAME]`: with `model=`, the scenario file is swept under that model
/// revision of the same source (ADR-0054), and the bundle's identity records it.
pub fn predict_as(
    file: &str,
    directory: &str,
    runs: u64,
    model: Option<&str>,
    build: &BuildProvenance,
) -> Result<Vec<String>> {
    let opened = scenario_run::open(file)?;
    let Model::ComputeMesh(read) = &opened.model else {
        return Err(Error::Argument(
            "predict compares a model with a real system; only a modeled system's scenario (computemesh-1.2.1 or computemesh-1.3.0-rc.3, or its revision computemesh-1.3.0-rc.3+m2) has one"
                .into(),
        ));
    };
    let mut overridden = read.clone();
    if let Some(name) = model {
        overridden.version = model_override(name, read)?;
    }
    let scenario = &overridden;
    let model_runs = sweep(scenario, runs)?;
    let prediction = Prediction::of(
        &scenario.name,
        scenario.version.name(),
        scenario.version.source(),
        &base_name(file),
        &sha256::hex_digest(opened.text.as_bytes()),
        &model_runs,
    )?;
    let content = prediction.to_json().pretty() + "\n";
    let path = format!("{}-prediction.json", prediction.name);
    let bundle = Bundle {
        command: "predict",
        experiment: prediction.name.clone(),
        identity: {
            let mut identity = vec![
                ("command", Json::str("predict")),
                ("scenario_file", file_json(file, &opened.text)),
                ("runs", Json::int(runs)),
                ("varied", Json::str("seed")),
            ];
            if let Some(name) = model {
                identity.push(("model", Json::str(name)));
            }
            Json::Object(
                identity
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect(),
            )
        },
        runs: Runs {
            expected: runs as usize,
            completed: model_runs.len(),
            failed: 0,
            cancelled: 0,
        },
        invariants: Json::object([
            ("measured", Json::Bool(true)),
            ("outcomes", Json::int(prediction.outcomes.len() as u64)),
            (
                "invariant_failure_runs",
                Json::int(
                    model_runs
                        .iter()
                        .filter(|r| {
                            r.checks
                                .iter()
                                .any(|(_, k, s)| k == "invariant" && s == "fail")
                        })
                        .count() as u64,
                ),
            ),
        ]),
        rendering: Json::Null,
        artifacts: vec![Artifact {
            path: path.clone(),
            kind: PREDICTION_KIND,
            content: content.into_bytes(),
            facts: vec![("runs".into(), Json::int(runs))],
        }],
        build: build.clone(),
        executable: crate::provenance::executable_digest(),
    };
    let manifest = bundle.commit(Path::new(directory))?;
    let dir = Path::new(directory);
    let mut lines = vec![
        format!("wrote {}", dir.join(&path).display()),
        format!("wrote {} (evidence manifest)", manifest.display()),
    ];
    for (outcome, n) in &prediction.outcomes {
        lines.push(format!("# outcome {outcome}: {n} of {runs} runs"));
    }
    for p in &prediction.properties {
        lines.push(format!(
            "# {} {}: {} ({} pass, {} fail, {} not exercised)",
            p.kind,
            p.id,
            p.predicted(),
            p.pass,
            p.fail,
            p.not_exercised
        ));
    }
    lines.push(format!(
        "# predicted from {runs} model runs, seeds {} to {}: simulated results, not measurements",
        prediction.seed_from, prediction.seed_to
    ));
    Ok(lines)
}

/// What `compare` printed and its exit status: 0 without a discrepancy, 1 with one.
pub struct Compared {
    pub lines: Vec<String>,
    pub status: i32,
}

/// `compare PREDICTION OBSERVATION... DIR`.
pub fn compare(
    prediction_file: &str,
    observation_files: &[String],
    directory: &str,
    build: &BuildProvenance,
) -> Result<Compared> {
    if observation_files.is_empty() {
        return Err(Error::Argument(
            "compare needs at least one observation file".into(),
        ));
    }
    let prediction_text = files::read_text("prediction", prediction_file)?;
    let prediction = Prediction::parse(&prediction_text)
        .map_err(|e| Error::Argument(format!("{prediction_file}: {e}")))?;
    let mut observations = Vec::new();
    let mut texts = Vec::new();
    for file in observation_files {
        let text = files::read_text("observation", file)?;
        let observation =
            Observation::parse(&text).map_err(|e| Error::Argument(format!("{file}: {e}")))?;
        observations.push((
            observation,
            base_name(file),
            sha256::hex_digest(text.as_bytes()),
        ));
        texts.push((file.clone(), text));
    }
    let plain: Vec<Observation> = observations.iter().map(|(o, _, _)| o.clone()).collect();
    let differential = differential::compare(&prediction, &plain)?;
    let report = differential
        .to_json(
            &prediction,
            (
                &base_name(prediction_file),
                &sha256::hex_digest(prediction_text.as_bytes()),
            ),
            &observations,
        )
        .pretty()
        + "\n";
    let table = differential.table()?;
    let observed_runs: usize = plain.iter().map(|o| o.runs.len()).sum();
    let name = prediction.name.clone();
    let header = build.line(&name, observed_runs);
    let mut identity = vec![
        ("command".to_string(), Json::str("compare")),
        (
            "prediction_file".to_string(),
            file_json(prediction_file, &prediction_text),
        ),
    ];
    identity.push((
        "observation_files".to_string(),
        Json::Array(texts.iter().map(|(f, t)| file_json(f, t)).collect()),
    ));
    let bundle = Bundle {
        command: "compare",
        experiment: name.clone(),
        identity: Json::Object(identity),
        runs: Runs {
            expected: observed_runs,
            completed: observed_runs,
            failed: 0,
            cancelled: 0,
        },
        invariants: Json::object([
            ("measured", Json::Bool(true)),
            ("summary", differential.summary()),
            (
                "discrepancies",
                Json::int(differential.discrepancies() as u64),
            ),
        ]),
        rendering: Json::Null,
        artifacts: vec![
            Artifact {
                path: format!("{name}-differential.json"),
                kind: DIFFERENTIAL_KIND,
                content: report.into_bytes(),
                facts: vec![(
                    "discrepancies".into(),
                    Json::int(differential.discrepancies() as u64),
                )],
            },
            Artifact {
                path: format!("{name}-differential.csv"),
                kind: DIFFERENTIAL_TABLE_KIND,
                content: format!("{header}\n{}", table.to_csv()).into_bytes(),
                facts: vec![("rows".into(), Json::int(table.rows().len() as u64))],
            },
        ],
        build: build.clone(),
        executable: crate::provenance::executable_digest(),
    };
    let manifest = bundle.commit(Path::new(directory))?;
    let dir = Path::new(directory);
    let mut lines: Vec<String> = bundle
        .artifacts
        .iter()
        .map(|a| format!("wrote {}", dir.join(&a.path).display()))
        .collect();
    lines.push(format!("wrote {} (evidence manifest)", manifest.display()));
    for v in differential
        .verdicts
        .iter()
        .filter(|v| v.verdict == "discrepancy" || v.verdict == "reproduced")
    {
        lines.push(format!(
            "# {} run {}: {} {} (predicted {}, observed {})",
            v.observation, v.run, v.property, v.verdict, v.predicted, v.observed
        ));
    }
    lines.push(format!(
        "# {} verdicts over {observed_runs} observed runs: {}",
        differential.verdicts.len(),
        differential
            .verdict_names()
            .iter()
            .map(|v| format!("{} {v}", differential.count(v)))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    for v in differential
        .verdicts
        .iter()
        .filter(|v| v.verdict == "not_modelled" && v.observed == "fail")
    {
        lines.push(format!(
            "# {} run {}: {} failed against the documentation, not the model ({})",
            v.observation, v.run, v.property, v.predicted
        ));
    }
    let fixtures = plain
        .iter()
        .filter(|o| o.evidence_class == differential::FIXTURE_CLASS)
        .count();
    lines.push(if fixtures > 0 {
        format!(
            "# {fixtures} of {} observation files are hand-written fixtures, not real runs: nothing here is about ComputeMesh",
            plain.len()
        )
    } else {
        "# observed runs are implementation tests of ComputeMesh on one host; predictions are simulated results".into()
    });
    Ok(Compared {
        lines,
        status: if differential.discrepancies() > 0 {
            1
        } else {
            0
        },
    })
}

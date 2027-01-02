//! `predict SCENARIO DIR [runs=N]` and `compare PREDICTION OBSERVATION... DIR` (ADR-0052, D1): the model sweep and
//! the files. The formats and the verdicts are in [`crate::differential`]. Nothing here opens a socket or starts a
//! process: observations arrive as files.

use super::files;
use super::scenario_run;
use crate::differential::{self, Observation, OffsetPrediction, Prediction, Swept};
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::bundle::{Artifact, Bundle, Runs};
use crate::evidence::Json;
use crate::provenance::BuildProvenance;
use crate::target;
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

/// `predict SCENARIO DIR [runs=N]`.
pub fn predict(
    file: &str,
    directory: &str,
    runs: u64,
    build: &BuildProvenance,
) -> Result<Vec<String>> {
    predict_as(file, directory, runs, None, build)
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
    predict_with(file, directory, runs, model, None, build)
}

/// `predict SCENARIO DIR [runs=N] [model=NAME] [sweep=FILE]`: with `sweep=`, every seed is also run with one fault
/// moved by each offset a reviewed `chronos-sweep/1` file declares (ADR-0055). The prediction is named
/// `<scenario>-swept`, records the sweep file, its decision and reason, and keeps each offset's own aggregate; the
/// scenario file, and so the SHA-256 the real runs realized, is unchanged.
pub fn predict_with(
    file: &str,
    directory: &str,
    runs: u64,
    model: Option<&str>,
    sweep_file: Option<&str>,
    build: &BuildProvenance,
) -> Result<Vec<String>> {
    let opened = scenario_run::open(file)?;
    let name = opened.scenario.name();
    let Some(read) = opened.scenario.predictable() else {
        let models: Vec<&str> = target::ALL.observable().flat_map(|t| t.models()).collect();
        return Err(Error::Argument(format!(
            "predict compares a model with a real system; only a modeled system's scenario ({}) has one",
            models.join(", ")
        )));
    };
    let overridden;
    let scenario = match model {
        None => read,
        Some(model) => {
            overridden = read.read_as(&opened.text, model)?;
            overridden.as_ref()
        }
    };
    let scenario_sha256 = sha256::hex_digest(opened.text.as_bytes());
    let swept = match sweep_file {
        None => None,
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| Error::Argument(format!("Cannot read the sweep file {path}: {e}")))?;
            let widened = scenario.widen(&text, &base_name(file), &scenario_sha256)?;
            Some((widened, text, path))
        }
    };
    let (model_runs, by_offset) = match &swept {
        None => (scenario.sweep(runs)?, Vec::new()),
        Some((widened, _, _)) => {
            let mut all = Vec::new();
            let mut by_offset = Vec::new();
            for (offset, variant) in &widened.variants {
                let these = variant.sweep(runs)?;
                let alone = Prediction::of(
                    name,
                    scenario.model(),
                    scenario.source(),
                    &base_name(file),
                    &scenario_sha256,
                    &these,
                )?;
                by_offset.push(OffsetPrediction::of(*offset, &alone));
                all.extend(these);
            }
            (all, by_offset)
        }
    };
    let mut prediction = Prediction::of(
        name,
        scenario.model(),
        scenario.source(),
        &base_name(file),
        &scenario_sha256,
        &model_runs,
    )?;
    if let Some((declared, text, path)) = &swept {
        prediction.name = format!("{name}-swept");
        prediction.swept = Some(Swept {
            file: base_name(path),
            sha256: sha256::hex_digest(text.as_bytes()),
            decision: declared.decision.clone(),
            reason: declared.reason.clone(),
            fault: declared.fault.clone(),
            offsets: declared.variants.iter().map(|(o, _)| *o).collect(),
            by_offset,
        });
    }
    let total_runs = model_runs.len() as u64;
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
                (
                    "varied",
                    Json::str(if swept.is_some() {
                        differential::VARIED_SWEPT
                    } else {
                        differential::VARIED_SEED
                    }),
                ),
            ];
            if let Some(name) = model {
                identity.push(("model", Json::str(name)));
            }
            if let Some((_, text, path)) = &swept {
                identity.push(("sweep_file", file_json(path, text)));
            }
            Json::Object(
                identity
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect(),
            )
        },
        runs: Runs {
            expected: total_runs as usize,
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
            facts: vec![("runs".into(), Json::int(total_runs))],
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
        lines.push(format!("# outcome {outcome}: {n} of {total_runs} runs"));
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
    if let Some(swept) = &prediction.swept {
        let first = &swept.by_offset[0];
        for o in &swept.by_offset {
            let differing: Vec<String> = o
                .properties
                .iter()
                .zip(&first.properties)
                .filter(|(a, _)| swept.by_offset.iter().any(|b| !b.properties.contains(a)))
                .map(|((id, pass, fail, ne), _)| {
                    format!("{id} {pass} pass, {fail} fail, {ne} not exercised")
                })
                .collect();
            lines.push(format!(
                "# offset {:+}: {} runs; properties that differ between offsets: {}",
                o.offset,
                o.runs,
                if differing.is_empty() {
                    "none".to_string()
                } else {
                    differing.join("; ")
                }
            ));
        }
        lines.push(format!(
            "# predicted from {total_runs} model runs, seeds {} to {} at offsets {:?} of {} ({}, sweep file {}): simulated results, not measurements",
            prediction.seed_from,
            prediction.seed_to,
            swept.offsets,
            swept.fault.compact(),
            swept.decision,
            swept.file
        ));
    } else {
        lines.push(format!(
            "# predicted from {runs} model runs, seeds {} to {}: simulated results, not measurements",
            prediction.seed_from, prediction.seed_to
        ));
    }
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
    let mut missing: Vec<(String, usize)> = Vec::new();
    for run in plain.iter().flat_map(|o| &o.runs) {
        for u in differential::unseen(&prediction, run)? {
            match missing.iter_mut().find(|(what, _)| *what == u.what) {
                Some((_, runs)) => *runs += 1,
                None if u.measurement => missing.push((u.what, 1)),
                None => {}
            }
        }
    }
    if !missing.is_empty() {
        let each = missing.iter().map(|(what, n)| format!("{what} in {n}"));
        lines.push(format!(
            "# {} measurements of the prediction are missing, and no verdict says so: {}",
            missing.len(),
            each.collect::<Vec<_>>().join("; ")
        ));
    }
    for v in differential
        .verdicts
        .iter()
        .filter(|v| v.verdict == differential::NOT_MODELLED && v.observed == "fail")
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
            "# {fixtures} of {} observation files are hand-written fixtures, not real runs: nothing here is about {}",
            plain.len(),
            differential.title
        )
    } else {
        format!(
            "# observed runs are implementation tests of {} on one host; predictions are simulated results",
            differential.title
        )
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

/// `observation-check FILE`: reads an observation as `compare` would, so that a harness can test its output where it is
/// written, without a prediction.
pub fn observation_check(file: &str) -> Result<Vec<String>> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| Error::Argument(format!("Cannot read the observation {file}: {e}")))?;
    let o = Observation::parse(&text).map_err(|e| Error::Argument(format!("{file}: {e}")))?;
    Ok(vec![
        format!(
            "# {} is a readable chronos-observation/{}: {} at {}, {} runs, by {} at {}",
            base_name(file),
            o.version,
            o.system,
            o.system_revision,
            o.runs.len(),
            o.harness,
            o.harness_revision
        ),
        format!("# evidence class: {}", o.evidence_class),
        format!("# realizes {} with SHA-256 {}", o.scenario_file, o.scenario_sha256),
        "# not checked here: whether that scenario, its properties and its measurements are a prediction's; compare does that".into(),
    ])
}

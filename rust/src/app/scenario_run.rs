//! `scenario FILE DIR` (ADR-0046, ADR-0047): one run named by a `chronos-scenario/1` file, written as an evidence
//! bundle: for the Raft model the run file with its trace, and for both models the trace as JSON lines, the invariant
//! report, and a `chronos-evidence/1` manifest. File I/O stays here and in [`super::files`].

use super::catalog;
use super::experiments::Loaded;
use super::files;
use super::report::{input_json, written};
use super::run_commands::Scenarios;
use super::run_file::Provenance;
use crate::computemesh::scenario::{self as mesh, CmScenario};
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::{Artifact, Bundle, Json, Runs};
use crate::provenance::BuildProvenance;
use crate::scenario::{trace_json, InvariantReport, Scenario, ScenarioFile};
use std::path::Path;

/// A scenario file, read and resolved before anything runs: its text and its values, with, for the Raft model, the
/// one-run plan it stands for and the scripts that plan reads.
pub struct Opened {
    pub file: String,
    pub text: String,
    pub model: Model,
}

/// What a scenario file names, by model.
pub enum Model {
    Raft {
        scenario: Box<ScenarioFile>,
        loaded: Box<Loaded>,
    },
    ComputeMesh(Box<CmScenario>),
}

/// Reads and checks a scenario file and the scripts it names; any problem is invalid input, reported before anything
/// runs. Scripts are read relative to the scenario file's directory.
pub fn open(file: &str) -> Result<Opened> {
    let text = files::read_text("scenario", file)?;
    open_text(file, text)
}

/// Checks a scenario's text as [`open`] does a file's; `file` names it and places the scripts it reads (ADR-0049:
/// explored and minimized scenarios are never read from disk).
pub fn open_text(file: &str, text: String) -> Result<Opened> {
    let model = match Scenario::parse(&text)? {
        Scenario::Raft(scenario) => {
            let (runner, inputs) = catalog::runner_and_inputs(&scenario.plan, file)?;
            let loaded = Loaded {
                plan: scenario.plan.clone(),
                runner,
                file: file.to_string(),
                text: scenario.plan_text.clone(),
                inputs,
            };
            Model::Raft {
                scenario: Box::new(scenario),
                loaded: Box::new(loaded),
            }
        }
        Scenario::ComputeMesh(scenario) => Model::ComputeMesh(Box::new(scenario)),
    };
    Ok(Opened {
        file: file.to_string(),
        text,
        model,
    })
}

/// What the result files hold, before they are written: built from the run alone, so the same scenario gives the same
/// bytes on every build but for the run file's provenance line and seal. A ComputeMesh run has no run file (ADR-0047).
pub struct Outputs {
    pub run_file: Option<String>,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub trace_json: String,
    pub events: usize,
    pub report: InvariantReport,
}

/// Runs the scenario's one run.
pub fn execute(opened: &Opened, provenance: &Provenance) -> Result<Outputs> {
    let (scenario, loaded) = match &opened.model {
        Model::Raft { scenario, loaded } => (scenario, loaded),
        Model::ComputeMesh(scenario) => return execute_mesh(scenario),
    };
    let runs = loaded.plan.runs();
    let [spec] = runs.as_slice() else {
        return Err(Error::State(format!(
            "A scenario is one run, not {}",
            runs.len()
        )));
    };
    let executed = Scenarios::of(loaded)?.execute(spec)?;
    let file = executed.file(provenance, true)?;
    let trace = executed.run.cluster.network().trace();
    let violations = executed.run.cluster.violations()?;
    let report = InvariantReport::of(
        &scenario.name,
        &scenario.model,
        &scenario.scenario,
        scenario.seed,
        &file.trace_digest,
        trace,
        &violations,
    );
    let trace_json = trace_json::lines(
        &trace_json::Header {
            name: &scenario.name,
            model: &scenario.model,
            seed: scenario.seed,
            trace_sha256: &file.trace_digest,
            trace_lines: file.trace_lines,
        },
        trace,
    );
    Ok(Outputs {
        run_file: Some(file.format()?),
        trace_lines: file.trace_lines,
        trace_sha256: file.trace_digest.clone(),
        trace_json,
        events: trace.len(),
        report,
    })
}

/// Runs a ComputeMesh scenario (ADR-0047): the trace's text is hashed as a run file's would be, but not written.
fn execute_mesh(scenario: &CmScenario) -> Result<Outputs> {
    let run = mesh::run(scenario)?;
    let trace = run.network.trace();
    let trace_json = trace_json::lines(
        &trace_json::Header {
            name: &scenario.name,
            model: crate::computemesh::MODEL,
            seed: scenario.seed,
            trace_sha256: &run.trace_sha256,
            trace_lines: run.trace_lines,
        },
        trace,
    );
    Ok(Outputs {
        run_file: None,
        trace_lines: run.trace_lines,
        trace_sha256: run.trace_sha256.clone(),
        trace_json,
        events: trace.len(),
        report: run.report,
    })
}

/// What `scenario` printed and its exit status: 0 when every invariant held, 1 when one was violated. Hypotheses
/// (ADR-0047) are reported but never change the status.
pub struct Written {
    pub lines: Vec<String>,
    pub status: i32,
}

/// Runs the scenario and writes its bundle into `directory`.
pub fn run(opened: &Opened, directory: &str, build: &BuildProvenance) -> Result<Written> {
    let outputs = execute(opened, &Provenance::of_build(build))?;
    let name = match &opened.model {
        Model::Raft { scenario, .. } => scenario.name.clone(),
        Model::ComputeMesh(scenario) => scenario.name.clone(),
    };
    let name = &name;
    let report = &outputs.report;
    let report_text = report.to_json().pretty();
    let mut files = Vec::new();
    if let Some(run_file) = &outputs.run_file {
        files.push((
            Artifact {
                path: format!("{name}.run"),
                kind: "run-file",
                content: run_file.clone().into_bytes(),
                facts: vec![
                    ("trace_lines".into(), Json::int(outputs.trace_lines as u64)),
                    ("trace_sha256".into(), Json::str(&outputs.trace_sha256)),
                ],
            },
            "run file with its trace".to_string(),
        ));
    }
    files.extend([
        (
            Artifact {
                path: format!("{name}-trace.jsonl"),
                kind: "trace-json-lines",
                content: outputs.trace_json.clone().into_bytes(),
                facts: vec![("events".into(), Json::int(outputs.events as u64))],
            },
            format!("{} trace events as JSON lines", outputs.events),
        ),
        (
            Artifact {
                path: format!("{name}-invariants.json"),
                kind: "invariant-report",
                content: report_text.into_bytes(),
                facts: vec![
                    ("verdict".into(), Json::str(report.verdict())),
                    ("violations".into(), Json::int(report.violations() as u64)),
                ],
            },
            format!("invariant report, {}", report.verdict()),
        ),
    ]);
    let bundle = Bundle {
        command: "scenario",
        experiment: name.clone(),
        identity: identity(opened),
        runs: Runs {
            expected: 1,
            completed: 1,
            failed: 0,
            cancelled: 0,
        },
        invariants: Json::object([
            ("measured", Json::Bool(true)),
            ("report", Json::str(format!("{name}-invariants.json"))),
            ("verdict", Json::str(report.verdict())),
            ("summary", report.summary()),
            ("passed", Json::Bool(report.verdict() == "pass")),
        ]),
        rendering: Json::Null,
        artifacts: files.iter().map(|(artifact, _)| artifact.clone()).collect(),
        build: build.clone(),
        executable: crate::provenance::executable_digest(),
    };
    let manifest = bundle.commit(Path::new(directory))?;
    let mut lines = written(directory, &files, &manifest);
    let invariants: Vec<_> = report
        .checks
        .iter()
        .filter(|c| c.kind == crate::scenario::report::INVARIANT)
        .collect();
    lines.push(format!(
        "# invariants: {} ({} checks: {} passed, {} failed, {} not exercised; {} violations)",
        report.verdict(),
        invariants.len(),
        invariants.iter().filter(|c| c.status() == "pass").count(),
        invariants.iter().filter(|c| c.status() == "fail").count(),
        invariants
            .iter()
            .filter(|c| c.status() == "not_exercised")
            .count(),
        report.violations()
    ));
    if report.extra.is_some() {
        lines.push(format!(
            "# hypotheses: {} of {} failed ({} violations); they test claims about the modeled code and do not change the exit status",
            report.checks.iter().filter(|c| c.kind == crate::scenario::report::HYPOTHESIS && c.status() == "fail").count(),
            report.checks.iter().filter(|c| c.kind == crate::scenario::report::HYPOTHESIS).count(),
            report.hypothesis_violations()
        ));
    }
    Ok(Written {
        lines,
        status: i32::from(report.verdict() != "pass"),
    })
}

/// The bundle's identity: the scenario file as read, the plan it stands for and each script (Raft), and the resolved
/// values.
fn identity(opened: &Opened) -> Json {
    let file_name = Path::new(&opened.file)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let scenario_file = Json::object([
        ("file", Json::str(file_name)),
        ("bytes", Json::int(opened.text.len() as u64)),
        (
            "sha256",
            Json::str(sha256::hex_digest(opened.text.as_bytes())),
        ),
        ("text", Json::str(&opened.text)),
    ]);
    let (scenario, loaded) = match &opened.model {
        Model::Raft { scenario, loaded } => (scenario, loaded),
        Model::ComputeMesh(scenario) => {
            return Json::object([
                ("command", Json::str("scenario")),
                ("scenario_file", scenario_file),
                ("resolved", scenario.resolved()),
                (
                    "model_source",
                    Json::str(crate::computemesh::MODEL_SOURCE),
                ),
                (
                    "randomness",
                    Json::str("SplitMix64 keyed streams, one per independent consumer, seeded from the run's seed (ADR-0007)"),
                ),
                (
                    "scheduler",
                    Json::str("logical ticks of 250 ms of simulated time; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001, ADR-0047)"),
                ),
            ]);
        }
    };
    let plan = &loaded.plan;
    Json::object([
        ("command", Json::str("scenario")),
        ("scenario_file", scenario_file),
        (
            "plan",
            Json::object([
                ("file", Json::Null),
                ("bytes", Json::int(loaded.text.len() as u64)),
                (
                    "sha256",
                    Json::str(sha256::hex_digest(loaded.text.as_bytes())),
                ),
                ("text", Json::str(&loaded.text)),
            ]),
        ),
        (
            "inputs",
            Json::Array(loaded.inputs.iter().map(input_json).collect()),
        ),
        ("resolved", scenario.resolved()),
        ("canonical", Json::str(plan.format())),
        (
            "randomness",
            Json::str("SplitMix64 keyed streams, one per independent consumer, seeded from the run's seed (ADR-0007)"),
        ),
        (
            "scheduler",
            Json::str("logical ticks; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001)"),
        ),
    ])
}

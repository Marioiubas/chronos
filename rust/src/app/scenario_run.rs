//! `scenario FILE DIR` (ADR-0046): one run named by a `chronos-scenario/1` file, written as an evidence bundle: the run
//! file with its trace, the trace as JSON lines, the invariant report, and a `chronos-evidence/1` manifest. File I/O
//! stays here and in [`super::files`].

use super::catalog;
use super::experiments::Loaded;
use super::files;
use super::report::{input_json, written};
use super::run_commands::Scenarios;
use super::run_file::Provenance;
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::{Artifact, Bundle, Json, Runs};
use crate::provenance::BuildProvenance;
use crate::scenario::{trace_json, InvariantReport, ScenarioFile};
use std::path::Path;

/// A scenario file, read and resolved before anything runs: its text, its values, and the one-run plan it stands for
/// with the scripts that plan reads.
pub struct Opened {
    pub file: String,
    pub text: String,
    pub scenario: ScenarioFile,
    pub loaded: Loaded,
}

/// Reads and checks a scenario file and the scripts it names; any problem is invalid input, reported before anything
/// runs. Scripts are read relative to the scenario file's directory.
pub fn open(file: &str) -> Result<Opened> {
    let text = files::read_text("scenario", file)?;
    let scenario = ScenarioFile::parse(&text)?;
    let (runner, inputs) = catalog::runner_and_inputs(&scenario.plan, file)?;
    let loaded = Loaded {
        plan: scenario.plan.clone(),
        runner,
        file: file.to_string(),
        text: scenario.plan_text.clone(),
        inputs,
    };
    Ok(Opened {
        file: file.to_string(),
        text,
        scenario,
        loaded,
    })
}

/// What the three result files hold, before they are written: built from the run alone, so the same scenario gives
/// the same bytes on every build but for the run file's provenance line and seal.
pub struct Outputs {
    pub run_file: String,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub trace_json: String,
    pub events: usize,
    pub report: InvariantReport,
}

/// Runs the scenario's one run.
pub fn execute(opened: &Opened, provenance: &Provenance) -> Result<Outputs> {
    let runs = opened.loaded.plan.runs();
    let [spec] = runs.as_slice() else {
        return Err(Error::State(format!(
            "A scenario is one run, not {}",
            runs.len()
        )));
    };
    let executed = Scenarios::of(&opened.loaded)?.execute(spec)?;
    let file = executed.file(provenance, true)?;
    let scenario = &opened.scenario;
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
        run_file: file.format()?,
        trace_lines: file.trace_lines,
        trace_sha256: file.trace_digest.clone(),
        trace_json,
        events: trace.len(),
        report,
    })
}

/// What `scenario` printed and its exit status: 0 when every invariant held, 1 when one was violated.
pub struct Written {
    pub lines: Vec<String>,
    pub status: i32,
}

/// Runs the scenario and writes its bundle into `directory`.
pub fn run(opened: &Opened, directory: &str, build: &BuildProvenance) -> Result<Written> {
    let outputs = execute(opened, &Provenance::of_build(build))?;
    let scenario = &opened.scenario;
    let name = &scenario.name;
    let report = &outputs.report;
    let report_text = report.to_json().pretty();
    let files = vec![
        (
            Artifact {
                path: format!("{name}.run"),
                kind: "run-file",
                content: outputs.run_file.clone().into_bytes(),
                facts: vec![
                    ("trace_lines".into(), Json::int(outputs.trace_lines as u64)),
                    ("trace_sha256".into(), Json::str(&outputs.trace_sha256)),
                ],
            },
            "run file with its trace".to_string(),
        ),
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
    ];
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
    lines.push(format!(
        "# invariants: {} ({} checks: {} passed, {} failed, {} not exercised; {} violations)",
        report.verdict(),
        report.checks.len(),
        report
            .checks
            .iter()
            .filter(|c| c.status() == "pass")
            .count(),
        report
            .checks
            .iter()
            .filter(|c| c.status() == "fail")
            .count(),
        report
            .checks
            .iter()
            .filter(|c| c.status() == "not_exercised")
            .count(),
        report.violations()
    ));
    Ok(Written {
        lines,
        status: i32::from(report.verdict() != "pass"),
    })
}

/// The bundle's identity: the scenario file as read, the plan it stands for, each script, and the resolved values.
fn identity(opened: &Opened) -> Json {
    let file_name = Path::new(&opened.file)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let plan = &opened.loaded.plan;
    Json::object([
        ("command", Json::str("scenario")),
        (
            "scenario_file",
            Json::object([
                ("file", Json::str(file_name)),
                ("bytes", Json::int(opened.text.len() as u64)),
                ("sha256", Json::str(sha256::hex_digest(opened.text.as_bytes()))),
                ("text", Json::str(&opened.text)),
            ]),
        ),
        (
            "plan",
            Json::object([
                ("file", Json::Null),
                ("bytes", Json::int(opened.loaded.text.len() as u64)),
                (
                    "sha256",
                    Json::str(sha256::hex_digest(opened.loaded.text.as_bytes())),
                ),
                ("text", Json::str(&opened.loaded.text)),
            ]),
        ),
        (
            "inputs",
            Json::Array(opened.loaded.inputs.iter().map(input_json).collect()),
        ),
        ("resolved", opened.scenario.resolved()),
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

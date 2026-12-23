//! `scenario FILE DIR` (ADR-0046, ADR-0047): one run named by a `chronos-scenario/1` file, written as an evidence
//! bundle: for the Raft model the run file with its trace, and for both models the trace as JSON lines, the invariant
//! report, and a `chronos-evidence/1` manifest. File I/O stays here and in [`super::files`].

use super::files;
use super::report::written;
use super::run_file::Provenance;
use crate::digest::sha256;
use crate::error::Result;
use crate::evidence::{Artifact, Bundle, Json, Runs};
use crate::provenance::BuildProvenance;
use crate::target::{self, Scenario};
use std::path::Path;

/// A scenario file, read and resolved before anything runs.
pub struct Opened {
    pub file: String,
    pub text: String,
    pub scenario: Box<dyn Scenario>,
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
    let scenario = target::ALL.of_scenario(&text)?.open(file, &text)?;
    Ok(Opened {
        file: file.to_string(),
        text,
        scenario,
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
    let outputs = opened.scenario.run(&Provenance::of_build(build))?;
    let name = opened.scenario.name();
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
        experiment: name.to_string(),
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

/// The bundle's identity: the scenario file as read, and what its target adds.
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
    let mut fields = vec![
        ("command", Json::str("scenario")),
        ("scenario_file", scenario_file),
    ];
    fields.extend(opened.scenario.identity());
    Json::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

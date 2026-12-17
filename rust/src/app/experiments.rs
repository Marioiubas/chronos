//! The experiment commands (ADR-0011), ported from Java's `ExperimentCommands`: `experiment PLAN` prints one CSV row
//! per run, and `timeline PLAN` one row per run with its time metrics (ADR-0014). `report PLAN DIR`, which also draws
//! charts, is not ported yet (ADR-0041). File I/O stays here.

use super::catalog;
use crate::error::{argument, Result};
use crate::experiment::{ExperimentPlan, ExperimentRunner};
use std::io::ErrorKind;

/// A parsed plan with a runner that knows every scenario it names.
pub struct Loaded {
    pub plan: ExperimentPlan,
    pub runner: ExperimentRunner,
}

/// A plan as Java reads it: UTF-8, with Java's message when the file cannot be read.
pub fn read_plan(file: &str) -> Result<ExperimentPlan> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            // Java's NoSuchFileException and AccessDeniedException name the file; other errors say what failed.
            let message = match error.kind() {
                ErrorKind::NotFound | ErrorKind::PermissionDenied => file.to_string(),
                _ if std::path::Path::new(file).is_dir() => "Is a directory".to_string(),
                _ => error.to_string(),
            };
            return argument(format!("Cannot read plan {file}: {message}"));
        }
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return argument(format!("Cannot read plan {file}: Input length = 1"));
    };
    ExperimentPlan::parse(&text)
}

/// Resolves a parsed plan against the demos; any problem is invalid input, reported before anything runs.
pub fn load(plan: ExperimentPlan) -> Result<Loaded> {
    let runner = catalog::runner_for(&plan)?;
    Ok(Loaded { plan, runner })
}

/// The run table as CSV: deterministic, with no provenance, so it can be compared as a fixture.
pub fn csv(loaded: &Loaded) -> Result<String> {
    Ok(loaded.runner.run(&loaded.plan)?.to_csv())
}

/// The per-run timeline table as CSV (ADR-0014), like [`csv`]: no provenance.
pub fn timeline_csv(loaded: &Loaded) -> Result<String> {
    Ok(loaded.runner.execute(&loaded.plan)?.timelines.to_csv())
}

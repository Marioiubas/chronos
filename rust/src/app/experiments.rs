//! The experiment commands (ADR-0011), ported from Java's `ExperimentCommands`: `experiment PLAN` prints one CSV row
//! per run, and `timeline PLAN` one row per run with its time metrics (ADR-0014). `report PLAN DIR`, which also draws
//! charts, is not ported yet (ADR-0041). File I/O stays here.

use super::{catalog, files};
use crate::error::Result;
use crate::experiment::{ExperimentPlan, ExperimentRunner};

/// A parsed plan with a runner that knows every scenario it names.
pub struct Loaded {
    pub plan: ExperimentPlan,
    pub runner: ExperimentRunner,
}

/// A plan as Java reads it: UTF-8, with Java's message when the file cannot be read.
pub fn read_plan(file: &str) -> Result<ExperimentPlan> {
    ExperimentPlan::parse(&files::read_text("plan", file)?)
}

/// Resolves a parsed plan against the demos and the lab scripts it names, read relative to `file`'s directory; any
/// problem is invalid input, reported before anything runs.
pub fn load(plan: ExperimentPlan, file: &str) -> Result<Loaded> {
    let runner = catalog::runner_for(&plan, file)?;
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

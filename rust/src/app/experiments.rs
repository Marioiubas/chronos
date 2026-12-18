//! The experiment commands (ADR-0011), ported from Java's `ExperimentCommands`: `experiment PLAN` prints one CSV row
//! per run, and `timeline PLAN` one row per run with its time metrics (ADR-0014). `report PLAN DIR`, which also writes
//! charts and an evidence manifest, is in [`super::report`] (ADR-0042). File I/O stays in `app`.

use super::catalog::{self, Input};
use super::files;
use crate::error::Result;
use crate::experiment::{ExperimentPlan, ExperimentRunner};

/// A parsed plan with a runner that knows every scenario it names, and what was read to build it: the plan's file name
/// and text, and each script it names (ADR-0042 records their digests).
pub struct Loaded {
    pub plan: ExperimentPlan,
    pub runner: ExperimentRunner,
    pub file: String,
    pub text: String,
    pub inputs: Vec<Input>,
}

/// Reads, parses, and resolves a plan as Java's `ExperimentCommands.load` does, with Java's messages; scripts are read
/// relative to the plan's directory. Any problem is invalid input, reported before anything runs.
pub fn open(file: &str) -> Result<Loaded> {
    let text = files::read_text("plan", file)?;
    let plan = ExperimentPlan::parse(&text)?;
    let (runner, inputs) = catalog::runner_and_inputs(&plan, file)?;
    Ok(Loaded {
        plan,
        runner,
        file: file.to_string(),
        text,
        inputs,
    })
}

/// The run table as CSV: deterministic, with no provenance, so it can be compared as a fixture.
pub fn csv(loaded: &Loaded) -> Result<String> {
    Ok(loaded.runner.run(&loaded.plan)?.to_csv())
}

/// The per-run timeline table as CSV (ADR-0014), like [`csv`]: no provenance.
pub fn timeline_csv(loaded: &Loaded) -> Result<String> {
    Ok(loaded.runner.execute(&loaded.plan)?.timelines.to_csv())
}

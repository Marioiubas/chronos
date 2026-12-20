//! The experiment runner (ADR-0011), ported from Java's `chronos.experiment` (ADR-0041): plans, cluster shapes, the
//! metrics of a run, its timeline (ADR-0014), result tables, and the runner. The scenario catalog lives in `app`.

mod cluster;
mod metric;
mod plan;
mod run_metrics;
mod runner;
mod table;
mod timeline;

pub use cluster::ClusterShape;
pub use metric::{Group, Metric};
pub(crate) use plan::valid_name;
pub use plan::{ExperimentPlan, RunSpec, Variation, DRIFT_COLUMN, MAX_SEEDS, SCHEMA};
pub use run_metrics::{catch_up_ticks, far_messages, RunMetrics, ScenarioRun};
pub use runner::{
    group_columns, metrics, reported, run_columns, summarize, summarize_timelines, timeline_of,
    Body, ExperimentRunner, Results, Scenario, SERIES_STEP,
};
pub use table::{describe, two_decimals, ResultTable};
pub use timeline::{Series, TimeMetric, Timeline};

#[cfg(test)]
mod timeline_tests;

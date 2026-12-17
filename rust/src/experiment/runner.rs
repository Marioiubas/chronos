//! Runs every run of a plan, one after another, and measures each (ADR-0011), ported from Java's `ExperimentRunner`:
//! its metrics and its timeline (ADR-0014), both from the same finished run. The scenario catalog is injected, so the
//! runner knows no demo by name. A run without a plan cluster uses its scenario's own (ADR-0015).

use super::cluster::ClusterShape;
use super::metric::Metric;
use super::plan::{ExperimentPlan, DRIFT_COLUMN};
use super::run_metrics::{RunMetrics, ScenarioRun};
use super::table::{describe, ResultTable};
use super::timeline::{Series, TimeMetric, Timeline};
use crate::consensus::Membership;
use crate::error::{argument, Result};
use crate::network::NetworkConditions;
use std::collections::BTreeMap;

/// Ticks between the samples of the series table; the time metrics use every tick.
pub const SERIES_STEP: u64 = 10;

/// The body of a scenario: one run on a cluster shape under conditions that carry the seed.
pub type Body = Box<dyn Fn(NetworkConditions, &ClusterShape) -> Result<ScenarioRun>>;

/// Something an experiment can run once per seed, set of conditions, and cluster (Java's `Scenario`): a name, its own
/// cluster, the smallest cluster it makes sense on, and a body. Each call starts from scratch.
pub struct Scenario {
    pub name: String,
    pub shape: ClusterShape,
    pub minimum_nodes: i32,
    pub body: Body,
}

/// What one execution of a plan measures: the run table, the timeline table, and the series table.
pub struct Results {
    pub runs: ResultTable,
    pub timelines: ResultTable,
    pub series: ResultTable,
}

pub struct ExperimentRunner {
    catalog: BTreeMap<String, Scenario>,
}

impl ExperimentRunner {
    pub fn new(scenarios: Vec<Scenario>) -> Result<ExperimentRunner> {
        let mut catalog = BTreeMap::new();
        for scenario in scenarios {
            let name = scenario.name.clone();
            if catalog.insert(name.clone(), scenario).is_some() {
                return argument(format!("Two scenarios are named {name}"));
            }
        }
        Ok(ExperimentRunner { catalog })
    }

    /// The scenario names this runner can run, in alphabetical order.
    pub fn scenario_names(&self) -> Vec<&str> {
        self.catalog.keys().map(String::as_str).collect()
    }

    /// Fails on the first scenario the catalog does not know, or the first plan cluster with fewer nodes than a
    /// scenario needs, before anything runs.
    pub fn require_runnable(&self, plan: &ExperimentPlan) -> Result<()> {
        for name in &plan.scenarios {
            let scenario = self.scenario(name)?;
            for cluster in &plan.clusters {
                if cluster.nodes < scenario.minimum_nodes {
                    return argument(format!(
                        "Scenario {name} needs at least {} nodes, not cluster {}",
                        scenario.minimum_nodes,
                        cluster.format()
                    ));
                }
            }
        }
        Ok(())
    }

    /// One row per run, in plan order: the run's identity, then every metric the plan reports.
    pub fn run(&self, plan: &ExperimentPlan) -> Result<ResultTable> {
        Ok(self.execute(plan)?.runs)
    }

    /// Runs every run of the plan once and measures it both ways; rows are in plan order.
    pub fn execute(&self, plan: &ExperimentPlan) -> Result<Results> {
        self.require_runnable(plan)?;
        let measured = metrics(plan);
        let mut run_columns = run_columns(plan);
        run_columns.extend(measured.iter().map(|metric| metric.column().to_string()));
        let time_metrics = reported(&plan.series);
        let mut timeline_columns = self::run_columns(plan);
        timeline_columns.push("end_tick".into());
        timeline_columns.extend(
            time_metrics
                .iter()
                .map(|metric| metric.column().to_string()),
        );
        let mut run_rows = Vec::new();
        let mut timeline_rows = Vec::new();
        // Groups in order of first appearance, each with its runs' timelines.
        let mut groups: Vec<(Vec<String>, Vec<Timeline>)> = Vec::new();
        for spec in plan.runs() {
            let scenario = self.scenario(&spec.scenario)?;
            let shape = spec.cluster.as_ref().unwrap_or(&scenario.shape);
            let run = (scenario.body)(spec.conditions()?, shape)?;
            let metrics = RunMetrics::of(&run)?;
            let timeline = timeline_of(&run)?;
            let mut group = vec![spec.scenario.clone()];
            if let Some(cluster) = &spec.cluster {
                group.extend(cluster.cells());
            }
            let jitter = spec.variation.jitter.to_string();
            let loss = spec.variation.loss.to_string();
            let mut identity = group.clone();
            identity.extend([spec.seed.to_string(), jitter.clone(), loss.clone()]);
            group.extend([jitter, loss]);
            // ADR-0029: the drift, when the plan names one, is the last identity and group cell.
            if let Some(drift) = spec.variation.drift {
                identity.push(drift.to_string());
                group.push(drift.to_string());
            }
            let mut run_row = identity.clone();
            run_row.extend(measured.iter().map(|metric| cell(metrics.get(*metric))));
            run_rows.push(run_row);
            let mut timeline_row = identity;
            timeline_row.push(timeline.end().to_string());
            timeline_row.extend(
                time_metrics
                    .iter()
                    .map(|metric| cell(timeline.metric(*metric))),
            );
            timeline_rows.push(timeline_row);
            match groups.iter_mut().find(|(key, _)| *key == group) {
                Some((_, timelines)) => timelines.push(timeline),
                None => groups.push((group, vec![timeline])),
            }
        }
        Ok(Results {
            runs: ResultTable::new(run_columns, run_rows)?,
            timelines: ResultTable::new(timeline_columns, timeline_rows)?,
            series: sample_series(group_columns(plan), &groups, &plan.series)?,
        })
    }

    fn scenario(&self, name: &str) -> Result<&Scenario> {
        match self.catalog.get(name) {
            Some(scenario) => Ok(scenario),
            None => argument(format!(
                "Unknown scenario {name}; known: {}",
                self.scenario_names().join(", ")
            )),
        }
    }
}

/// The timeline of a finished run, up to the tick it ended at; the window of confirmation and commits is its minimum
/// election timeout (Java's `Timeline.of(ScenarioRun)`).
pub fn timeline_of(run: &ScenarioRun) -> Result<Timeline> {
    let cluster = &run.cluster;
    let bootstrap = cluster.bootstrap();
    let bootstraps: BTreeMap<_, Membership> = cluster
        .members()
        .into_iter()
        .map(|id| {
            let membership = if bootstrap.contains(id) {
                bootstrap.clone()
            } else {
                Membership::EMPTY
            };
            (id, membership)
        })
        .collect();
    Timeline::of_bootstraps(
        cluster.network().trace(),
        bootstraps,
        cluster.network().now().ticks(),
        cluster.config().election_timeout_min,
    )
}

/// The time metrics a plan with these series reports: `unconfirmed_ticks` only with `confirmed`, `stalled_ticks` and
/// `longest_stall` only with `committing`; the others always.
pub fn reported(series: &[Series]) -> Vec<TimeMetric> {
    TimeMetric::ALL
        .into_iter()
        .filter(|metric| match metric {
            TimeMetric::UnconfirmedTicks => series.contains(&Series::Confirmed),
            TimeMetric::StalledTicks | TimeMetric::LongestStall => {
                series.contains(&Series::Committing)
            }
            _ => true,
        })
        .collect()
}

/// The columns that identify a run of `plan`: scenario, the cluster's, seed, jitter, loss, and the drift if named.
pub fn run_columns(plan: &ExperimentPlan) -> Vec<String> {
    with_clusters(plan, &["scenario", "seed", "jitter", "loss"])
}

/// The columns that identify a group of `plan`: scenario, the cluster's, jitter, loss, and the drift if named.
pub fn group_columns(plan: &ExperimentPlan) -> Vec<String> {
    with_clusters(plan, &["scenario", "jitter", "loss"])
}

fn with_clusters(plan: &ExperimentPlan, columns: &[&str]) -> Vec<String> {
    let mut all = vec![columns[0].to_string()];
    all.extend(plan.cluster_columns());
    all.extend(columns[1..].iter().map(|column| column.to_string()));
    if plan.names_drift() {
        all.push(DRIFT_COLUMN.into());
    }
    all
}

/// The metrics a run of `plan` reports: every run metric, and each group it measures.
pub fn metrics(plan: &ExperimentPlan) -> Vec<Metric> {
    Metric::ALL
        .iter()
        .copied()
        .filter(|metric| plan.measures(metric.group()))
        .collect()
}

/// The per-group summary of `plan`'s run table, over every metric it reports.
pub fn summarize(plan: &ExperimentPlan, runs: &ResultTable) -> Result<ResultTable> {
    let columns: Vec<String> = metrics(plan)
        .iter()
        .map(|m| m.column().to_string())
        .collect();
    runs.summary(&group_columns(plan), &columns)
}

/// The per-group summary of `plan`'s timeline table, over every time metric it reports.
pub fn summarize_timelines(plan: &ExperimentPlan, timelines: &ResultTable) -> Result<ResultTable> {
    let columns: Vec<String> = reported(&plan.series)
        .iter()
        .map(|m| m.column().to_string())
        .collect();
    timelines.summary(&group_columns(plan), &columns)
}

/// Every [`SERIES_STEP`]th tick of each requested series, described over the group's runs that reached it.
fn sample_series(
    group_columns: Vec<String>,
    groups: &[(Vec<String>, Vec<Timeline>)],
    requested: &[Series],
) -> Result<ResultTable> {
    let mut columns = group_columns;
    columns.extend(["series", "tick", "runs", "mean", "min", "max"].map(String::from));
    let mut rows = Vec::new();
    for (key, timelines) in groups {
        let last = timelines.iter().map(Timeline::end).max().unwrap_or(0);
        for series in requested {
            let mut tick = 0;
            while tick <= last {
                let mut cells = Vec::new();
                for timeline in timelines {
                    if tick <= timeline.end() {
                        cells.push(timeline.value(*series, tick)?.to_string());
                    }
                }
                let mut row = key.clone();
                row.push(series.column().into());
                row.push(tick.to_string());
                let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
                row.extend(describe(&cells)?);
                rows.push(row);
                tick += SERIES_STEP;
            }
        }
    }
    ResultTable::new(columns, rows)
}

fn cell(value: Option<i64>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

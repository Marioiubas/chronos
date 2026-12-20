//! `report PLAN DIR`, `charts PLAN TABLES DIR`, and `axis-check PLAN DIR` (ADR-0042, after Java's
//! `ExperimentCommands.report` and `AxisCheck.report`, ADR-0011, ADR-0014, ADR-0037).
//!
//! `report` writes the tables Java writes, under the same names and with the same CSV below the provenance line, and
//! draws the same charts from them with the Rust chart engine. `charts` draws those charts from tables already written
//! (a committed dataset, say) without running anything. Each command also writes an evidence manifest, transactionally,
//! and prints Java's `# wrote` lines followed by one for the manifest.

use super::axis_check;
use super::catalog::Input;
use super::experiments::Loaded;
use super::files;
use crate::chart::{
    self, png, Bar, BarChart, ChartData, Line, LineChart, LineData, Point, MAX_LINES,
};
use crate::digest::sha256;
use crate::error::{argument, Error, Result};
use crate::evidence::{Artifact, Bundle, Json, Runs};
use crate::experiment::{
    summarize, summarize_timelines, ClusterShape, ExperimentPlan, Metric, ResultTable, Series,
    Variation, DRIFT_COLUMN, SERIES_STEP,
};
use crate::lab::LabScript;
use crate::provenance::BuildProvenance;
use std::collections::BTreeMap;
use std::path::Path;

/// The width of a chart with up to [`FULL_WIDTH_BARS`] bars; wider charts keep their slot (see [`chart_width`]).
pub const CHART_WIDTH: u32 = 1100;
pub const CHART_HEIGHT: u32 = 560;
pub const FULL_WIDTH_BARS: u32 = 10;
/// Characters per label line; one line fits a bar's slot in a ten-bar chart.
pub const LABEL_LINE: usize = 16;

/// [`CHART_WIDTH`], widened in proportion beyond [`FULL_WIDTH_BARS`] bars so every bar keeps a ten-bar chart's slot.
pub fn chart_width(bars: usize) -> u32 {
    let bars = u32::try_from(bars).unwrap_or(u32::MAX);
    CHART_WIDTH.max(CHART_WIDTH.saturating_mul(bars) / FULL_WIDTH_BARS)
}

/// `-n5-t20-40-h8` and so on for a plan cluster, nothing without one, as in Java's file names.
pub fn tag(cluster: Option<&ClusterShape>) -> String {
    cluster
        .map(|shape| format!("-{}", shape.tag()))
        .unwrap_or_default()
}

/// A cluster's identity columns and cells, or none.
fn cells(cluster: Option<&ClusterShape>) -> BTreeMap<String, String> {
    cluster
        .map(|shape| shape.columns().into_iter().zip(shape.cells()).collect())
        .unwrap_or_default()
}

/// The cluster as a subtitle prefix, or nothing.
fn caption(cluster: Option<&ClusterShape>) -> String {
    cluster
        .map(|shape| format!("cluster {}; ", shape.format()))
        .unwrap_or_default()
}

/// A scenario name as label lines of at most [`LABEL_LINE`] characters, broken after `-`, `:`, or `/`, as Java's
/// `ExperimentCommands.wrap` breaks it.
pub fn wrap(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut start = 0;
    for (i, c) in chars.iter().enumerate() {
        if matches!(c, '-' | ':' | '/') || i == chars.len() - 1 {
            let part: String = chars[start..=i].iter().collect();
            if !line.is_empty() && line.chars().count() + part.chars().count() > LABEL_LINE {
                lines.push(std::mem::take(&mut line));
            }
            line.push_str(&part);
            start = i + 1;
        }
    }
    lines.push(line);
    lines.join("\n")
}

fn number(text: &str, what: &str) -> Result<f64> {
    text.parse()
        .map_err(|_| Error::State(format!("The {what} {text:?} is not a number")))
}

/// One bar per group of one cluster (all groups without clusters): the metric's mean with a whisker from its minimum to
/// its maximum, as Java's `ExperimentCommands.chart` builds it.
pub fn bar_data(
    plan: &ExperimentPlan,
    all_groups: &ResultTable,
    metric: Metric,
    cluster: Option<&ClusterShape>,
) -> Result<ChartData> {
    let summary = all_groups.rows_where(&cells(cluster))?;
    let column = metric.column();
    let means = summary.column(&format!("{column}_mean"))?;
    let lows = summary.column(&format!("{column}_min"))?;
    let highs = summary.column(&format!("{column}_max"))?;
    let scenarios = summary.column("scenario")?;
    let jitters = summary.column("jitter")?;
    let losses = summary.column("loss")?;
    let drifts = if plan.names_drift() {
        Some(summary.column(DRIFT_COLUMN)?)
    } else {
        None
    };
    let mut bars = Vec::new();
    for i in 0..means.len() {
        let drift = drifts
            .as_ref()
            .map(|d| format!("\ndrift {}‰", d[i]))
            .unwrap_or_default();
        let label = format!(
            "{}\njitter {}\nloss {}‰{drift}",
            wrap(&scenarios[i]),
            jitters[i],
            losses[i]
        );
        if means[i].is_empty() {
            bars.push(Bar::new(format!("{label}\n(no data)"), 0.0, 0.0, 0.0)?);
        } else {
            bars.push(Bar::new(
                label,
                number(&means[i], "mean")?,
                number(&lows[i], "minimum")?,
                number(&highs[i], "maximum")?,
            )?);
        }
    }
    ChartData::new(
        format!("{}: {column}", plan.name),
        format!(
            "{}mean per group over {} seeds; whisker from minimum to maximum",
            caption(cluster),
            plan.seeds.len()
        ),
        bars,
    )
}

/// One line per scenario through the series' mean at each sampled tick, for one set of conditions and one cluster, as
/// Java's `ExperimentCommands.lines` builds it.
pub fn line_data(
    plan: &ExperimentPlan,
    series: &ResultTable,
    which: Series,
    variation: Variation,
    cluster: Option<&ClusterShape>,
) -> Result<LineData> {
    let jitter = variation.jitter.to_string();
    let loss = variation.loss.to_string();
    let mut lines = Vec::new();
    for scenario in &plan.scenarios {
        let mut wanted = cells(cluster);
        wanted.insert("scenario".into(), scenario.clone());
        wanted.insert("jitter".into(), jitter.clone());
        wanted.insert("loss".into(), loss.clone());
        wanted.insert("series".into(), which.column().into());
        if let Some(drift) = variation.drift {
            wanted.insert(DRIFT_COLUMN.into(), drift.to_string());
        }
        let samples = series.rows_where(&wanted)?;
        let ticks = samples.column("tick")?;
        let means = samples.column("mean")?;
        let points = ticks
            .iter()
            .zip(&means)
            .map(|(tick, mean)| Point::new(number(tick, "tick")?, number(mean, "mean")?))
            .collect::<Result<Vec<_>>>()?;
        lines.push(Line::new(scenario.clone(), points)?);
    }
    let drift = variation
        .drift
        .map(|d| format!(", drift {d}‰"))
        .unwrap_or_default();
    LineData::new(
        format!("{}: {}", plan.name, which.column()),
        format!(
            "{}jitter {jitter}, loss {loss}‰{drift}; mean over {} seeds, every {SERIES_STEP} ticks",
            caption(cluster),
            plan.seeds.len()
        ),
        "tick",
        lines,
    )
}

/// The clusters a plan charts separately: each of its cluster lines, or one pass without a cluster.
fn clusters(plan: &ExperimentPlan) -> Vec<Option<&ClusterShape>> {
    if plan.clusters.is_empty() {
        vec![None]
    } else {
        plan.clusters.iter().map(Some).collect()
    }
}

/// Fails before running when a plan with series lines names more scenarios than a line chart has lines.
fn require_chartable(plan: &ExperimentPlan) -> Result<()> {
    if !plan.series.is_empty() && plan.scenarios.len() > MAX_LINES {
        return argument(format!(
            "A plan with series lines can chart at most {MAX_LINES} scenarios, not {}",
            plan.scenarios.len()
        ));
    }
    Ok(())
}

/// A table file: the provenance line, then the CSV.
fn table_artifact(path: String, kind: &'static str, header: &str, table: &ResultTable) -> Artifact {
    Artifact {
        path,
        kind,
        content: format!("{header}\n{}", table.to_csv()).into_bytes(),
        facts: vec![("rows".into(), Json::int(table.rows().len() as u64))],
    }
}

/// Where a chart came from: the table it was drawn from, by name and content digest.
fn derived(path: &str, table: &ResultTable) -> Json {
    Json::object([
        ("path", Json::str(path)),
        (
            "sha256",
            Json::str(sha256::hex_digest(table.to_csv().as_bytes())),
        ),
    ])
}

/// The bar and line charts of a plan, drawn from its summary and series tables.
fn chart_artifacts(
    plan: &ExperimentPlan,
    summary: &ResultTable,
    series: Option<&ResultTable>,
) -> Result<(Vec<Artifact>, Vec<Artifact>)> {
    let summary_name = format!("{}-summary.csv", plan.name);
    let mut bars = Vec::new();
    for metric in &plan.charts {
        for cluster in clusters(plan) {
            let data = bar_data(plan, summary, *metric, cluster)?;
            let width = chart_width(data.bars.len());
            let count = data.bars.len();
            let canvas = BarChart::new(data, width, CHART_HEIGHT)?.render()?;
            bars.push(Artifact {
                path: format!("{}-{}{}.png", plan.name, metric.column(), tag(cluster)),
                kind: "bar-chart",
                content: png::encode(&canvas)?,
                facts: vec![
                    ("width".into(), Json::int(width)),
                    ("height".into(), Json::int(CHART_HEIGHT)),
                    ("metric".into(), Json::str(metric.column())),
                    (
                        "cluster".into(),
                        cluster.map_or(Json::Null, |c| Json::str(c.format())),
                    ),
                    ("bars".into(), Json::int(count as u64)),
                    ("derived_from".into(), derived(&summary_name, summary)),
                ],
            });
        }
    }
    let mut lines = Vec::new();
    if let Some(table) = series {
        let series_name = format!("{}-series.csv", plan.name);
        for which in &plan.series {
            for cluster in clusters(plan) {
                for variation in &plan.variations {
                    let data = line_data(plan, table, *which, *variation, cluster)?;
                    let count = data.lines.len();
                    let canvas = LineChart::new(data, CHART_WIDTH, CHART_HEIGHT)?.render()?;
                    let drift = variation
                        .drift
                        .map(|d| format!("-d{d}"))
                        .unwrap_or_default();
                    lines.push(Artifact {
                        path: format!(
                            "{}-{}{}-j{}-l{}{drift}.png",
                            plan.name,
                            which.column(),
                            tag(cluster),
                            variation.jitter,
                            variation.loss
                        ),
                        kind: "line-chart",
                        content: png::encode(&canvas)?,
                        facts: vec![
                            ("width".into(), Json::int(CHART_WIDTH)),
                            ("height".into(), Json::int(CHART_HEIGHT)),
                            ("series".into(), Json::str(which.column())),
                            (
                                "cluster".into(),
                                cluster.map_or(Json::Null, |c| Json::str(c.format())),
                            ),
                            ("conditions".into(), Json::str(variation.format())),
                            ("lines".into(), Json::int(count as u64)),
                            ("derived_from".into(), derived(&series_name, table)),
                        ],
                    });
                }
            }
        }
    }
    Ok((bars, lines))
}

/// What the chart engine was, for a manifest: enough to know whether two charts should be the same bytes.
pub fn rendering() -> Json {
    Json::object([
        ("engine", Json::str(chart::ENGINE)),
        ("font", Json::str(chart::font::NAME)),
        (
            "png",
            Json::str(format!(
                "8-bit RGB, filter 0, stored DEFLATE blocks of {} bytes, IDAT chunks of {} bytes",
                png::MAX_STORED_BLOCK,
                png::IDAT_CHUNK
            )),
        ),
        ("bar_chart", Json::str(format!("{CHART_WIDTH} wide, or {} per bar beyond {FULL_WIDTH_BARS} bars; {CHART_HEIGHT} high", CHART_WIDTH / FULL_WIDTH_BARS))),
        ("line_chart", Json::str(format!("{CHART_WIDTH} by {CHART_HEIGHT}"))),
    ])
}

/// The logical experiment: the command, the plan's text and digest, each input's digest, the resolved parameters, and
/// the semantics that make a run repeatable. Nothing here depends on the build, the machine, or the directory.
fn identity(command: &str, loaded: &Loaded, tables: &[(String, Vec<u8>)]) -> Json {
    let plan = &loaded.plan;
    let file_name = Path::new(&loaded.file)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut inputs: Vec<Json> = loaded.inputs.iter().map(input_json).collect();
    for (name, content) in tables {
        inputs.push(Json::object([
            ("role", Json::str("table")),
            ("file", Json::str(name)),
            ("bytes", Json::int(content.len() as u64)),
            ("sha256", Json::str(sha256::hex_digest(content))),
        ]));
    }
    Json::object([
        ("command", Json::str(command)),
        (
            "plan",
            Json::object([
                ("file", Json::str(file_name)),
                ("bytes", Json::int(loaded.text.len() as u64)),
                ("sha256", Json::str(sha256::hex_digest(loaded.text.as_bytes()))),
                ("text", Json::str(&loaded.text)),
            ]),
        ),
        ("inputs", Json::Array(inputs)),
        (
            "resolved",
            Json::object([
                ("name", Json::str(&plan.name)),
                ("scenarios", Json::Array(plan.scenarios.iter().map(Json::str).collect())),
                ("seeds", Json::Array(plan.seeds.iter().map(|s| Json::int(*s)).collect())),
                ("conditions", Json::Array(plan.variations.iter().map(|v| Json::str(v.format())).collect())),
                ("clusters", Json::Array(plan.clusters.iter().map(|c| Json::str(c.format())).collect())),
                ("charts", Json::Array(plan.charts.iter().map(|m| Json::str(m.column())).collect())),
                ("series", Json::Array(plan.series.iter().map(|s| Json::str(s.column())).collect())),
                ("measured", Json::Array(plan.measured.iter().map(|g| Json::str(g.label())).collect())),
                ("runs", Json::int(plan.runs().len() as u64)),
                ("canonical", Json::str(plan.format())),
            ]),
        ),
        (
            "randomness",
            Json::str("SplitMix64 keyed streams, one per independent consumer, seeded from each run's seed (ADR-0007)"),
        ),
        (
            "scheduler",
            Json::str("logical ticks; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001)"),
        ),
    ])
}

pub(crate) fn input_json(input: &Input) -> Json {
    let file = input
        .scenario
        .strip_prefix(super::catalog::SCRIPT_PREFIX)
        .unwrap_or(&input.scenario);
    Json::object([
        ("role", Json::str("script")),
        ("scenario", Json::str(&input.scenario)),
        ("file", Json::str(file)),
        ("bytes", Json::int(input.text.len() as u64)),
        (
            "sha256",
            Json::str(sha256::hex_digest(input.text.as_bytes())),
        ),
    ])
}

/// The invariant check of a run table: the runs whose `violations` cell (Raft's safety checks, counted per run) is
/// not zero, or that the plan does not measure it.
fn invariants(runs: &ResultTable) -> Result<Json> {
    if !runs.columns().iter().any(|c| c == "violations") {
        return Ok(Json::object([("measured", Json::Bool(false))]));
    }
    let cells = runs.column("violations")?;
    let mut failing = 0u64;
    let mut total = 0i128;
    for cell in &cells {
        let value: i128 = cell
            .parse()
            .map_err(|_| Error::State(format!("A violations cell {cell:?} is not a count")))?;
        total += value;
        failing += u64::from(value != 0);
    }
    Ok(Json::object([
        ("measured", Json::Bool(true)),
        ("column", Json::str("violations")),
        ("runs", Json::int(cells.len() as u64)),
        ("runs_with_violations", Json::int(failing)),
        ("violations", Json::int(total)),
        ("passed", Json::Bool(failing == 0)),
    ]))
}

/// The lines a command prints: Java's `# wrote` line per file, then the manifest's.
pub(crate) fn written(
    directory: &str,
    artifacts: &[(Artifact, String)],
    manifest: &Path,
) -> Vec<String> {
    let mut lines: Vec<String> = artifacts
        .iter()
        .map(|(artifact, what)| {
            format!(
                "# wrote {} ({what})",
                Path::new(directory).join(&artifact.path).display()
            )
        })
        .collect();
    lines.push(format!(
        "# wrote {} (evidence manifest)",
        manifest.display()
    ));
    lines
}

/// Runs the plan and writes its tables, charts, and evidence into `directory`: Java's report, file for file.
pub fn report(loaded: &Loaded, directory: &str, build: &BuildProvenance) -> Result<Vec<String>> {
    let plan = &loaded.plan;
    require_chartable(plan)?;
    let results = loaded.runner.execute(plan)?;
    let runs = &results.runs;
    let summary = summarize(plan, runs)?;
    let header = build.line(&plan.name, runs.rows().len());
    let name = &plan.name;
    let mut files: Vec<(Artifact, String)> = vec![
        (
            table_artifact(format!("{name}-runs.csv"), "runs-table", &header, runs),
            format!("{} runs", runs.rows().len()),
        ),
        (
            table_artifact(
                format!("{name}-summary.csv"),
                "summary-table",
                &header,
                &summary,
            ),
            format!("{} groups", summary.rows().len()),
        ),
    ];
    let series = if plan.series.is_empty() {
        None
    } else {
        Some(&results.series)
    };
    let (bars, lines) = chart_artifacts(plan, &summary, series)?;
    for artifact in bars {
        let what = format!("chart of {}", artifact_fact(&artifact, "metric"));
        files.push((artifact, what));
    }
    if !plan.series.is_empty() {
        let timeline_summary = summarize_timelines(plan, &results.timelines)?;
        files.push((
            table_artifact(
                format!("{name}-timeline.csv"),
                "timeline-table",
                &header,
                &results.timelines,
            ),
            format!("{} runs", results.timelines.rows().len()),
        ));
        files.push((
            table_artifact(
                format!("{name}-timeline-summary.csv"),
                "timeline-summary-table",
                &header,
                &timeline_summary,
            ),
            format!("{} groups", timeline_summary.rows().len()),
        ));
        files.push((
            table_artifact(
                format!("{name}-series.csv"),
                "series-table",
                &header,
                &results.series,
            ),
            format!("{} samples", results.series.rows().len()),
        ));
        for artifact in lines {
            let what = format!("line chart of {}", artifact_fact(&artifact, "series"));
            files.push((artifact, what));
        }
    }
    let expected = plan.runs().len();
    commit(
        loaded,
        "report",
        directory,
        build,
        files,
        &[],
        runs.rows().len(),
        expected,
        invariants(runs)?,
    )
}

/// Draws a plan's charts from the tables a report wrote into `tables` (its summary and, with series lines, its
/// series), without running anything, and writes them with evidence into `directory`.
pub fn charts(
    loaded: &Loaded,
    tables: &str,
    directory: &str,
    build: &BuildProvenance,
) -> Result<Vec<String>> {
    let plan = &loaded.plan;
    require_chartable(plan)?;
    let read = |suffix: &str| -> Result<(String, Vec<u8>, ResultTable)> {
        let name = format!("{}-{suffix}.csv", plan.name);
        let path = Path::new(tables).join(&name);
        let text = files::read_text("table", &path.to_string_lossy())?;
        let table = ResultTable::from_csv(
            std::str::from_utf8(chart_body(text.as_bytes())).expect("UTF-8 text"),
        )?;
        Ok((name, text.into_bytes(), table))
    };
    let (summary_name, summary_bytes, summary) = read("summary")?;
    let mut inputs = vec![(summary_name, summary_bytes)];
    let series = if plan.series.is_empty() {
        None
    } else {
        let (name, bytes, table) = read("series")?;
        inputs.push((name, bytes));
        Some(table)
    };
    let (bars, lines) = chart_artifacts(plan, &summary, series.as_ref())?;
    let mut files = Vec::new();
    for artifact in bars {
        let what = format!("chart of {}", artifact_fact(&artifact, "metric"));
        files.push((artifact, what));
    }
    for artifact in lines {
        let what = format!("line chart of {}", artifact_fact(&artifact, "series"));
        files.push((artifact, what));
    }
    let invariants = Json::object([
        ("measured", Json::Bool(false)),
        ("note", Json::str("drawn from tables; no run took place")),
    ]);
    commit(
        loaded, "charts", directory, build, files, &inputs, 0, 0, invariants,
    )
}

/// A table's CSV below its provenance line, if it has one.
fn chart_body(content: &[u8]) -> &[u8] {
    crate::evidence::bundle::body("summary-table", content)
}

/// Java's `axis-check PLAN DIR`: the axis table with a provenance line as `NAME-axis.csv`, with evidence.
pub fn axis_check(
    loaded: &Loaded,
    directory: &str,
    build: &BuildProvenance,
) -> Result<Vec<String>> {
    let plan = &loaded.plan;
    let mut scripts = BTreeMap::new();
    for input in &loaded.inputs {
        scripts.insert(input.scenario.clone(), LabScript::parse(&input.text)?);
    }
    let table = axis_check::table_of(plan, &scripts)?;
    let rows = table.rows().len();
    let header = build.line(&plan.name, rows);
    let files = vec![(
        table_artifact(
            format!("{}-axis.csv", plan.name),
            "axis-table",
            &header,
            &table,
        ),
        format!("{rows} runs"),
    )];
    let invariants = Json::object([("measured", Json::Bool(false))]);
    commit(
        loaded,
        "axis-check",
        directory,
        build,
        files,
        &[],
        rows,
        plan.runs().len(),
        invariants,
    )
}

/// `replay-check PLAN DIR` (ADR-0039, EXP-0043): the measures, their summary per group, and the replayed runs' run
/// table, each with the provenance of the Rust build, and an evidence manifest.
pub fn replay_check(
    loaded: &Loaded,
    directory: &str,
    build: &BuildProvenance,
) -> Result<Vec<String>> {
    let plan = &loaded.plan;
    let checked = super::run_commands::checked(loaded)?;
    let summary = super::run_commands::summary(plan, &checked.measures)?;
    let rows = checked.measures.rows().len();
    let header = build.line(&plan.name, rows);
    let name = &plan.name;
    let files = vec![
        (
            table_artifact(
                format!("{name}-replay.csv"),
                "replay-table",
                &header,
                &checked.measures,
            ),
            format!("{rows} runs"),
        ),
        (
            table_artifact(
                format!("{name}-replay-summary.csv"),
                "replay-summary-table",
                &header,
                &summary,
            ),
            format!("{} groups", summary.rows().len()),
        ),
        (
            table_artifact(
                format!("{name}-replayed-runs.csv"),
                "replayed-runs-table",
                &header,
                &checked.replayed_runs,
            ),
            format!("{} runs", checked.replayed_runs.rows().len()),
        ),
    ];
    let invariants = Json::object([("measured", Json::Bool(false))]);
    commit(
        loaded,
        "replay-check",
        directory,
        build,
        files,
        &[],
        rows,
        plan.runs().len(),
        invariants,
    )
}

fn artifact_fact(artifact: &Artifact, key: &str) -> String {
    artifact
        .facts
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.as_str())
        .unwrap_or_default()
        .to_string()
}

#[allow(clippy::too_many_arguments)]
fn commit(
    loaded: &Loaded,
    command: &'static str,
    directory: &str,
    build: &BuildProvenance,
    files: Vec<(Artifact, String)>,
    tables: &[(String, Vec<u8>)],
    completed: usize,
    expected: usize,
    invariants: Json,
) -> Result<Vec<String>> {
    let bundle = Bundle {
        command,
        experiment: loaded.plan.name.clone(),
        identity: identity(command, loaded, tables),
        runs: Runs {
            expected,
            completed,
            failed: 0,
            cancelled: 0,
        },
        invariants,
        rendering: rendering(),
        artifacts: files.iter().map(|(artifact, _)| artifact.clone()).collect(),
        build: build.clone(),
        executable: crate::provenance::executable_digest(),
    };
    let manifest = bundle.commit(Path::new(directory))?;
    Ok(written(directory, &files, &manifest))
}

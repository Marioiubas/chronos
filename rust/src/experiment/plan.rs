//! What to run and what to chart (ADR-0011), ported from Java's `ExperimentPlan`, in the line-based
//! `chronos-experiment/1` format. The runs are every scenario, then every cluster, then every conditions line, then
//! every seed, in that order. Scenario names are resolved by the runner, not here.

use super::cluster::ClusterShape;
use super::metric::{Group, Metric};
use super::timeline::Series;
use crate::app::options::number;
use crate::error::{argument, Error, Result};
use crate::network::NetworkConditions;
use std::collections::BTreeSet;

pub const SCHEMA: &str = "chronos-experiment/1";
/// An upper bound that keeps a mistyped range from running for hours.
pub const MAX_SEEDS: usize = 10_000;
/// The identity column after `loss` when the plan's conditions name a drift (ADR-0029).
pub const DRIFT_COLUMN: &str = "drift";

/// The network conditions of one group of runs, without the seed: jitter, loss, and since ADR-0029 the clock drift of
/// every server, when the line names one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variation {
    pub jitter: i64,
    pub loss: i32,
    pub drift: Option<i32>,
}

impl Variation {
    pub fn new(jitter: i64, loss: i32, drift: Option<i32>) -> Result<Variation> {
        // Validate through the type that will use the values.
        NetworkConditions::new(0, jitter, loss, drift.unwrap_or(0), 0)?;
        Ok(Variation {
            jitter,
            loss,
            drift,
        })
    }

    /// The conditions of one run; a drift the line does not name is 0.
    pub fn with_seed(&self, seed: i64) -> Result<NetworkConditions> {
        NetworkConditions::new(seed, self.jitter, self.loss, self.drift.unwrap_or(0), 0)
    }

    /// The plan text after `conditions`, for example `jitter=1 loss=50 drift=300`.
    pub fn format(&self) -> String {
        match self.drift {
            Some(drift) => format!("jitter={} loss={} drift={drift}", self.jitter, self.loss),
            None => format!("jitter={} loss={}", self.jitter, self.loss),
        }
    }

    /// As Java's record prints, without the drift when the line names none.
    fn record(&self) -> String {
        match self.drift {
            Some(drift) => format!(
                "Variation[jitter={}, loss={}, drift={drift}]",
                self.jitter, self.loss
            ),
            None => format!("Variation[jitter={}, loss={}]", self.jitter, self.loss),
        }
    }
}

/// One run of the plan; without a cluster it runs on the scenario's own.
#[derive(Debug, Clone)]
pub struct RunSpec {
    pub scenario: String,
    pub cluster: Option<ClusterShape>,
    pub seed: i64,
    pub variation: Variation,
}

impl RunSpec {
    /// The conditions of this run: its line's and its seed, with its cluster's bandwidth if it names one (ADR-0034).
    pub fn conditions(&self) -> Result<NetworkConditions> {
        let conditions = self.variation.with_seed(self.seed)?;
        match &self.cluster {
            Some(cluster) => cluster.apply_to_conditions(conditions),
            None => Ok(conditions),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExperimentPlan {
    pub name: String,
    pub scenarios: Vec<String>,
    pub seeds: Vec<i64>,
    pub variations: Vec<Variation>,
    pub charts: Vec<Metric>,
    pub series: Vec<Series>,
    pub clusters: Vec<ClusterShape>,
    pub measured: BTreeSet<Group>,
}

/// A property each cluster line has or none has, with the message that says so.
type ShapeTest = fn(&ClusterShape) -> bool;

impl ExperimentPlan {
    /// Java's compact constructor: the same checks in the same order.
    pub fn checked(self) -> Result<ExperimentPlan> {
        if !valid_name(&self.name) {
            return argument(format!(
                "A plan name is lowercase words joined by hyphens: {}",
                self.name
            ));
        }
        require_distinct_and_present("scenario", &self.scenarios, |s| s.clone())?;
        require_distinct_and_present("seed", &self.seeds, |s| s.to_string())?;
        require_distinct_and_present("conditions", &self.variations, Variation::record)?;
        if self.charts.iter().collect::<BTreeSet<_>>().len() != self.charts.len() {
            return argument("Each chart metric may appear once");
        }
        if self.series.iter().collect::<BTreeSet<_>>().len() != self.series.len() {
            return argument("Each series may appear once");
        }
        for (i, cluster) in self.clusters.iter().enumerate() {
            if self.clusters[..i].contains(cluster) {
                return argument("Each cluster may appear once");
            }
        }
        let mixed = |field: fn(&ClusterShape) -> bool| {
            let named: BTreeSet<bool> = self.clusters.iter().map(field).collect();
            named.len() > 1
        };
        let checks: [(ShapeTest, &str); 9] = [
            (|c| c.latency.is_some(), "a latency"),
            (|c| c.regions.is_some(), "regions"),
            (|c| c.snapshot.is_some(), "a snapshot threshold"),
            (|_| false, ""),
            (|c| c.expiry.is_some(), "a session timeout"),
            (|c| c.max_sessions.is_some(), "a bound on open sessions"),
            (|c| c.bandwidth.is_some(), "a bandwidth"),
            (|c| c.chunk.is_some(), "a snapshot chunk"),
            (|c| c.disk.is_some(), "a disk"),
        ];
        for (i, (field, what)) in checks.into_iter().enumerate() {
            if i == 3 {
                // The drift sits between the threshold and the timeout in Java's order of checks.
                let drifts: BTreeSet<bool> =
                    self.variations.iter().map(|v| v.drift.is_some()).collect();
                if drifts.len() > 1 {
                    return argument("Either every conditions line names a drift or none does");
                }
                continue;
            }
            if mixed(field) {
                let verb = if what == "regions" {
                    "names regions"
                } else {
                    "names"
                };
                return argument(if what == "regions" {
                    format!("Either every cluster line {verb} or none does")
                } else {
                    format!("Either every cluster line {verb} {what} or none does")
                });
            }
        }
        if self.measured.contains(&Group::Run) {
            return argument(
                "Run metrics are always measured; only the optional groups are listed",
            );
        }
        for metric in &self.charts {
            if metric.group() != Group::Run && !self.measured.contains(&metric.group()) {
                return argument(format!(
                    "Charting {} needs the line metrics {}",
                    metric.column(),
                    metric.group().label()
                ));
            }
        }
        if self.seeds.iter().any(|seed| *seed < 0) {
            return argument("Seeds are non-negative");
        }
        Ok(self)
    }

    /// True when the plan measures this group's metrics; run metrics always.
    pub fn measures(&self, group: Group) -> bool {
        group == Group::Run || self.measured.contains(&group)
    }

    /// True when the plan's conditions lines name a clock drift (ADR-0029), which adds a `drift` column.
    pub fn names_drift(&self) -> bool {
        self.variations[0].drift.is_some()
    }

    /// The identity columns the plan's clusters add after `scenario`; none without `cluster` lines.
    pub fn cluster_columns(&self) -> Vec<String> {
        self.clusters
            .first()
            .map(ClusterShape::columns)
            .unwrap_or_default()
    }

    /// Every run in plan order: scenarios, then clusters (if any), then conditions, then seeds.
    pub fn runs(&self) -> Vec<RunSpec> {
        let shapes: Vec<Option<ClusterShape>> = if self.clusters.is_empty() {
            vec![None]
        } else {
            self.clusters.iter().cloned().map(Some).collect()
        };
        let mut runs = Vec::new();
        for scenario in &self.scenarios {
            for shape in &shapes {
                for variation in &self.variations {
                    for seed in &self.seeds {
                        runs.push(RunSpec {
                            scenario: scenario.clone(),
                            cluster: shape.clone(),
                            seed: *seed,
                            variation: *variation,
                        });
                    }
                }
            }
        }
        runs
    }

    /// The plan as text, with seeds written as ranges where they are consecutive.
    pub fn format(&self) -> String {
        let mut text = format!("# {SCHEMA} name={}\n", self.name);
        for scenario in &self.scenarios {
            text += &format!("scenario {scenario}\n");
        }
        for cluster in &self.clusters {
            text += &format!("cluster {}\n", cluster.format());
        }
        text += &format!("seeds {}\n", ranges(&self.seeds));
        for variation in &self.variations {
            text += &format!("conditions {}\n", variation.format());
        }
        for metric in &self.charts {
            text += &format!("chart {}\n", metric.column());
        }
        for series in &self.series {
            text += &format!("series {}\n", series.column());
        }
        for group in Group::ALL {
            if self.measured.contains(&group) {
                text += &format!("metrics {}\n", group.label());
            }
        }
        text
    }

    /// Reads a plan; blank lines and `#` comments after the header are ignored.
    pub fn parse(text: &str) -> Result<ExperimentPlan> {
        let mut name: Option<String> = None;
        let mut scenarios = Vec::new();
        let mut seeds: Option<Vec<i64>> = None;
        let mut variations = Vec::new();
        let mut charts = Vec::new();
        let mut series = Vec::new();
        let mut clusters = Vec::new();
        let mut measured = BTreeSet::new();
        let normalized = text.replace("\r\n", "\n");
        for (i, line) in java_lines(&normalized).into_iter().enumerate() {
            let parsed: Result<()> = (|| {
                if name.is_none() {
                    if !is_blank(line) {
                        name = Some(parse_header(line)?);
                    }
                    return Ok(());
                }
                if is_blank(line) || line.starts_with('#') {
                    return Ok(());
                }
                let (directive, argument_text) = line.split_once(' ').unwrap_or((line, ""));
                match directive {
                    "scenario" => scenarios.push(require_token(argument_text, "scenario NAME")?),
                    "seeds" => {
                        if seeds.is_some() {
                            return argument("Only one seeds line is allowed");
                        }
                        seeds = Some(parse_seeds(argument_text)?);
                    }
                    "conditions" => variations.push(parse_variation(argument_text)?),
                    "chart" => charts.push(Metric::parse(&require_token(
                        argument_text,
                        "chart METRIC",
                    )?)?),
                    "series" => series.push(Series::parse(&require_token(
                        argument_text,
                        "series NAME",
                    )?)?),
                    "cluster" => clusters.push(ClusterShape::parse(argument_text)?),
                    "metrics" => {
                        let group = parse_group(argument_text)?;
                        if !measured.insert(group) {
                            return argument(format!(
                                "Only one metrics {argument_text} line is allowed"
                            ));
                        }
                    }
                    other => return argument(format!("Unknown directive {other}")),
                }
                Ok(())
            })();
            if let Err(Error::Argument(message)) = parsed {
                return argument(format!("Line {}: {message}", i + 1));
            }
            parsed?;
        }
        let Some(name) = name else {
            return argument(format!("Missing the {SCHEMA} header"));
        };
        let Some(seeds) = seeds else {
            return argument("Missing the seeds line, for example seeds 1-20");
        };
        ExperimentPlan {
            name,
            scenarios,
            seeds,
            variations,
            charts,
            series,
            clusters,
            measured,
        }
        .checked()
    }
}

/// Java's `String.lines()`: split at line terminators, without a final empty line.
fn java_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
        .into_iter()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// Java's `String.isBlank()`: empty or white space only.
fn is_blank(line: &str) -> bool {
    line.chars().all(char::is_whitespace)
}

/// `[a-z0-9]+(-[a-z0-9]+)*`.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// An optional group by its label; the run metrics are not optional.
fn parse_group(label: &str) -> Result<Group> {
    for group in Group::ALL {
        if group != Group::Run && group.label() == label {
            return Ok(group);
        }
    }
    let expected: Vec<String> = Group::ALL[1..]
        .iter()
        .map(|group| format!("metrics {}", group.label()))
        .collect();
    argument(format!("Expected {}", expected.join(", ")))
}

fn parse_header(line: &str) -> Result<String> {
    let prefix = format!("# {SCHEMA} name=");
    match line.strip_prefix(&prefix) {
        Some(name) if !name.contains(' ') => Ok(name.to_string()),
        _ => argument(format!("Expected the header {prefix}NAME")),
    }
}

fn require_token(text: &str, usage: &str) -> Result<String> {
    if text.is_empty() || text.contains(' ') {
        return argument(format!("Expected {usage}"));
    }
    Ok(text.to_string())
}

/// `1-5,9,12-13`: ranges and single seeds, ascending and without overlaps.
fn parse_seeds(text: &str) -> Result<Vec<i64>> {
    let mut seeds: Vec<i64> = Vec::new();
    for part in text.split(',') {
        let bounds: Vec<&str> = part.split('-').collect();
        if bounds.len() > 2 || part.is_empty() {
            return argument(format!("Expected seeds like 1-20 or 1,4,9 but got {text}"));
        }
        let from: i64 = number(bounds[0])?;
        let to: i64 = if bounds.len() == 2 {
            number(bounds[1])?
        } else {
            from
        };
        if to < from {
            return argument(format!("A seed range must not run backwards: {part}"));
        }
        // Java's `for (seed = from; seed <= to; seed++)`: at Long.MAX_VALUE the increment wraps to Long.MIN_VALUE,
        // which is still <= to and fails the ascending check, so a range ending there is refused as Java refuses it.
        let mut seed = from;
        while seed <= to {
            if seeds.last().is_some_and(|last| seed <= *last) {
                return argument(format!("Seeds must be ascending without repeats: {text}"));
            }
            seeds.push(seed);
            if seeds.len() > MAX_SEEDS {
                return argument(format!("At most {MAX_SEEDS} seeds per plan"));
            }
            seed = seed.wrapping_add(1);
        }
    }
    Ok(seeds)
}

/// `jitter=J loss=L`, and since ADR-0029 optionally `drift=D` after them.
fn parse_variation(text: &str) -> Result<Variation> {
    let pairs: Vec<&str> = text.split(' ').collect();
    // Java's String.split drops trailing empty strings.
    let pairs: Vec<&str> = {
        let mut pairs = pairs;
        while pairs.last() == Some(&"") && pairs.len() > 1 {
            pairs.pop();
        }
        pairs
    };
    if pairs.len() < 2
        || pairs.len() > 3
        || !pairs[0].starts_with("jitter=")
        || !pairs[1].starts_with("loss=")
        || (pairs.len() == 3 && !pairs[2].starts_with("drift="))
    {
        return argument("Expected conditions jitter=TICKS loss=PER_MILLE [drift=PER_MILLE]");
    }
    let drift = if pairs.len() == 3 {
        Some(number(&pairs[2]["drift=".len()..])?)
    } else {
        None
    };
    Variation::new(
        number(&pairs[0]["jitter=".len()..])?,
        number(&pairs[1]["loss=".len()..])?,
        drift,
    )
}

fn ranges(seeds: &[i64]) -> String {
    let mut parts = Vec::new();
    let mut start = 0;
    for i in 1..=seeds.len() {
        if i == seeds.len() || seeds[i] != seeds[i - 1] + 1 {
            let (from, to) = (seeds[start], seeds[i - 1]);
            parts.push(if from == to {
                from.to_string()
            } else {
                format!("{from}-{to}")
            });
            start = i;
        }
    }
    parts.join(",")
}

fn require_distinct_and_present<T: PartialEq>(
    what: &str,
    values: &[T],
    show: impl Fn(&T) -> String,
) -> Result<()> {
    if values.is_empty() {
        return argument(format!("A plan needs at least one {what} line"));
    }
    for (i, value) in values.iter().enumerate() {
        if values[..i].contains(value) {
            return argument(format!("Repeated {what}: {}", show(value)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# chronos-experiment/1 name=majority-partition
scenario partition-minority-leader
scenario partition-majority-leader
seeds 1-3,7,9-10
conditions jitter=0 loss=0
conditions jitter=2 loss=50
chart accepted_not_applied
chart final_term
";

    fn rejected(fragment: &str, text: &str) {
        let message = ExperimentPlan::parse(text).expect_err(text).to_string();
        assert!(
            message.contains(fragment),
            "expected '{fragment}' in: {message}"
        );
    }

    #[test]
    fn parses_and_formats_exactly() {
        let plan = ExperimentPlan::parse(TEXT).unwrap();
        assert_eq!("majority-partition", plan.name);
        assert_eq!(
            vec!["partition-minority-leader", "partition-majority-leader"],
            plan.scenarios
        );
        assert_eq!(vec![1, 2, 3, 7, 9, 10], plan.seeds);
        assert_eq!(
            vec![Metric::AcceptedNotApplied, Metric::FinalTerm],
            plan.charts
        );
        assert_eq!(TEXT, plan.format());
        assert!(plan.series.is_empty());
        let with_series = format!("{TEXT}series available\nseries applied_spread\n");
        let timed = ExperimentPlan::parse(&with_series).unwrap();
        assert_eq!(vec![Series::Available, Series::AppliedSpread], timed.series);
        assert_eq!(with_series, timed.format());
        let commented = ExperimentPlan::parse(
            "\r\n# chronos-experiment/1 name=x\r\n\r\n# note\r\nscenario a\r\nseeds 0\r\nconditions jitter=0 loss=0\r\n",
        )
        .unwrap();
        assert_eq!(vec![0], commented.seeds);
        assert!(commented.charts.is_empty());
    }

    #[test]
    fn runs_go_scenario_then_conditions_then_seed() {
        let plan = ExperimentPlan::parse(
            "# chronos-experiment/1 name=p\nscenario a\nscenario b\nseeds 1-2\nconditions jitter=0 loss=0\nconditions jitter=3 loss=100\n",
        )
        .unwrap();
        let runs = plan.runs();
        assert_eq!(8, runs.len());
        let key = |r: &RunSpec| (r.scenario.clone(), r.seed, r.variation.jitter);
        assert_eq!(("a".to_string(), 1, 0), key(&runs[0]));
        assert_eq!(("a".to_string(), 2, 0), key(&runs[1]));
        assert_eq!(("a".to_string(), 1, 3), key(&runs[2]));
        assert_eq!(("b".to_string(), 2, 3), key(&runs[7]));
    }

    #[test]
    fn drifts_are_all_or_none_and_checked_with_line_numbers() {
        let drifted = "# chronos-experiment/1 name=d
scenario raft
seeds 1-2
conditions jitter=0 loss=0 drift=47
conditions jitter=1 loss=50 drift=300
";
        let plan = ExperimentPlan::parse(drifted).unwrap();
        assert!(plan.names_drift());
        assert_eq!(drifted, plan.format());
        assert_eq!("jitter=1 loss=50 drift=300", plan.variations[1].format());
        assert_eq!(
            Some(0),
            ExperimentPlan::parse(&drifted.replace("drift=47", "drift=0"))
                .unwrap()
                .variations[0]
                .drift
        );
        assert!(!ExperimentPlan::parse(TEXT).unwrap().names_drift());
        let base = "# chronos-experiment/1 name=x\nscenario a\nseeds 1\n";
        rejected(
            "Either every conditions line names a drift or none does",
            &format!("{base}conditions jitter=0 loss=0 drift=300\nconditions jitter=1 loss=0\n"),
        );
        rejected(
            "Line 4: Clock drift must be within 0..999 per mille, not 1000",
            &format!("{base}conditions jitter=0 loss=0 drift=1000\n"),
        );
        rejected(
            "Line 4: Expected conditions jitter=TICKS loss=PER_MILLE [drift=PER_MILLE]",
            &format!("{base}conditions jitter=0 loss=0 skew=5\n"),
        );
        rejected(
            "Line 4: Expected conditions jitter=TICKS loss=PER_MILLE [drift=PER_MILLE]",
            &format!("{base}conditions jitter=0 loss=0 drift=5 drift=6\n"),
        );
    }

    /// Java's seed loop wraps at Long.MAX_VALUE, and the wrapped seed is refused as out of order.
    #[test]
    fn a_seed_range_ending_at_the_largest_long_is_refused_as_java_refuses_it() {
        let base = "# chronos-experiment/1 name=x\nscenario a\n";
        rejected(
            "Line 3: Seeds must be ascending without repeats: 9223372036854775807",
            &format!("{base}seeds 9223372036854775807\nconditions jitter=0 loss=0\n"),
        );
        rejected(
            "Line 3: Seeds must be ascending without repeats: 9223372036854775806-9223372036854775807",
            &format!("{base}seeds 9223372036854775806-9223372036854775807\nconditions jitter=0 loss=0\n"),
        );
        let near = ExperimentPlan::parse(&format!(
            "{base}seeds 9223372036854775806\nconditions jitter=0 loss=0\n"
        ));
        assert_eq!(vec![i64::MAX - 1], near.unwrap().seeds);
    }

    #[test]
    fn bounds_on_open_sessions_are_checked() {
        let base =
            "# chronos-experiment/1 name=x\nscenario a\nseeds 1\nconditions jitter=0 loss=0\n";
        rejected(
            "The bound on open sessions is 0 (none) or a number of sessions, not -1",
            &format!("{base}cluster nodes=5 timeout=20-40 heartbeat=8 expiry=60 maxsessions=-1\n"),
        );
        let bounded =
            ClusterShape::parse("nodes=5 timeout=20-40 heartbeat=8 expiry=60 maxsessions=4")
                .unwrap();
        assert_eq!("n5-t20-40-h8-exp60-max4", bounded.tag());
    }
}

//! ADR-0049: bounded fault exploration over `chronos-space/1` files, and over `/2` files, which generate their
//! schedules (ADR-0066 P4), the tables that measure it, and the reductions
//! `minimize` tries. Pure: running scenarios and writing files are the app's.

pub mod coverage;
pub mod generate;
pub mod minimize;

use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::experiment::ResultTable;
use crate::scenario::report::{InvariantReport, HYPOTHESIS, INVARIANT};
use crate::target::Strike;
use generate::Generate;
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA: &str = "chronos-space/1";
/// `/1` with a `generate` block.
pub const SCHEMA_2: &str = "chronos-space/2";
const GENERATE: &str = "generate";
const KEYS: [&str; 8] = [
    "schema",
    "name",
    "base",
    "seeds",
    "axes",
    "target",
    "keep",
    "description",
];
pub const MAX_RUNS: u64 = 10_000;
pub const MAX_AXES: usize = 8;
pub const MAX_VALUES: usize = 64;
pub const MAX_KEEP: i128 = 100;
/// Columns a runs table always has; an axis may not take one of these names.
const FIXED: [&str; 9] = [
    "run",
    "seed",
    "verdict",
    "invariant_violations",
    "hypothesis_violations",
    "found",
    "failing_checks",
    "trace_sha256",
    "runs",
];

/// What counts as found in a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Invariants,
    Hypotheses,
    Check(String),
}

impl Target {
    pub fn parse(text: &str) -> Result<Target> {
        match text {
            "invariants" => Ok(Target::Invariants),
            "hypotheses" => Ok(Target::Hypotheses),
            _ => match text.strip_prefix("check:") {
                Some(id) if !id.is_empty() => Ok(Target::Check(id.to_string())),
                _ => argument(format!(
                    "target must be invariants, hypotheses, or check:ID, not {text}"
                )),
            },
        }
    }

    pub fn word(&self) -> String {
        match self {
            Target::Invariants => "invariants".into(),
            Target::Hypotheses => "hypotheses".into(),
            Target::Check(id) => format!("check:{id}"),
        }
    }

    /// Whether a run's report shows the target.
    pub fn found(&self, report: &InvariantReport) -> bool {
        match self {
            Target::Invariants => report.violations() > 0,
            Target::Hypotheses => report.hypothesis_violations() > 0,
            Target::Check(id) => target_violations(report, id) > 0,
        }
    }
}

/// The violations of one check in a report; 0 when the report has no such check.
pub fn target_violations(report: &InvariantReport, id: &str) -> usize {
    report
        .checks
        .iter()
        .find(|c| c.id == id)
        .map_or(0, |c| c.violations.len())
}

/// One axis: a path in the base and the values it takes there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Axis {
    pub name: String,
    pub path: Vec<String>,
    pub values: Vec<Json>,
    pub labels: Vec<String>,
}

/// A space file, read and checked.
#[derive(Debug, Clone)]
pub struct Space {
    pub name: String,
    pub base: Json,
    pub from: i64,
    pub to: i64,
    pub axes: Vec<Axis>,
    pub target: Target,
    pub keep: usize,
    pub description: Option<String>,
    /// The schedules of a `/2` file.
    pub generate: Option<Generate>,
}

/// One run of a space: its number from 1, its seed, the index of each axis's value, and that of its schedule in a
/// `/2` space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    pub index: u64,
    pub seed: i64,
    pub choices: Vec<usize>,
    pub schedule: Option<usize>,
}

impl Space {
    pub fn parse(text: &str) -> Result<Space> {
        let json = Json::parse(text)?;
        let generated = json.get("schema").and_then(Json::as_str) == Some(SCHEMA_2);
        let schema = if generated { SCHEMA_2 } else { SCHEMA };
        let Json::Object(fields) = &json else {
            return argument(format!("A {schema} file is one JSON object"));
        };
        let mut keys = KEYS.to_vec();
        if generated {
            keys.push(GENERATE);
        }
        for (key, _) in fields {
            if !keys.contains(&key.as_str()) {
                return argument(format!(
                    "Unknown key {key} in a {schema} file; the keys are {}",
                    keys.join(", ")
                ));
            }
        }
        if json.get("schema").and_then(Json::as_str) != Some(schema) {
            return argument(format!("Expected the schema {SCHEMA}"));
        }
        let name = json
            .get("name")
            .and_then(Json::as_str)
            .ok_or_else(|| crate::error::Error::Argument("Missing the name".into()))?
            .to_string();
        if !crate::experiment::valid_name(&name) {
            return argument(format!(
                "A space name is lowercase words joined by hyphens: {name}"
            ));
        }
        let base = match json.get("base") {
            Some(base @ Json::Object(fields)) => {
                for key in ["schema", "name", "seed"] {
                    if fields.iter().any(|(k, _)| k == key) {
                        return argument(format!(
                            "base must not hold {key}: the space supplies it"
                        ));
                    }
                }
                base.clone()
            }
            _ => return argument("base must be a scenario object"),
        };
        let seeds = json
            .get("seeds")
            .ok_or_else(|| crate::error::Error::Argument("Missing the seeds".into()))?;
        let bound = |key: &str| -> Result<i64> {
            match seeds.get(key).and_then(Json::as_int) {
                Some(v) if (0..=i128::from(i64::MAX)).contains(&v) => Ok(v as i64),
                _ => argument(format!("seeds.{key} must be a non-negative whole number")),
            }
        };
        let (from, to) = (bound("from")?, bound("to")?);
        if to < from {
            return argument(format!("seeds run from {from} to {to}: to is below from"));
        }
        let mut axes = Vec::new();
        for axis in json.get("axes").and_then(Json::as_array).unwrap_or(&[]) {
            axes.push(parse_axis(axis)?);
        }
        if json.get("axes").is_some() && json.get("axes").and_then(Json::as_array).is_none() {
            return argument("axes must be an array");
        }
        if axes.len() > MAX_AXES {
            return argument(format!("At most {MAX_AXES} axes, not {}", axes.len()));
        }
        for (i, axis) in axes.iter().enumerate() {
            if FIXED.contains(&axis.name.as_str())
                || [
                    "found",
                    "found_share",
                    "first_found_seed",
                    "runs_to_first_found",
                ]
                .contains(&axis.name.as_str())
                || (generated && axis.name == "schedule")
            {
                return argument(format!("An axis cannot be named {}", axis.name));
            }
            if axes[..i].iter().any(|a| a.name == axis.name) {
                return argument(format!("Two axes are named {}", axis.name));
            }
        }
        let target = Target::parse(
            json.get("target")
                .and_then(Json::as_str)
                .ok_or_else(|| crate::error::Error::Argument("Missing the target".into()))?,
        )?;
        let keep = match json.get("keep") {
            None => 1,
            Some(value) => match value.as_int() {
                Some(k) if (0..=MAX_KEEP).contains(&k) => k as usize,
                _ => return argument(format!("keep must be 0 to {MAX_KEEP}")),
            },
        };
        let description = match json.get("description") {
            None | Some(Json::Null) => None,
            Some(Json::Str(text)) => Some(text.clone()),
            Some(_) => return argument("description must be text or null"),
        };
        let mut space = Space {
            name,
            base,
            from,
            to,
            axes,
            target,
            keep,
            description,
            generate: None,
        };
        if generated {
            let block = json.get(GENERATE).ok_or_else(|| {
                crate::error::Error::Argument(format!("A {SCHEMA_2} file has a {GENERATE} block"))
            })?;
            let model = space.base.get("model").and_then(Json::as_str).unwrap_or("");
            let events = crate::target::ALL
                .of_model(model)
                .ok_or_else(|| crate::error::Error::Argument(crate::target::ALL.unknown(model)))?
                .events();
            let room = MAX_RUNS / space.size().max(1);
            space.generate = Some(Generate::parse(block, events, room)?);
        }
        if space.size() > MAX_RUNS {
            return argument(format!(
                "The space has {} runs; at most {MAX_RUNS}",
                space.size()
            ));
        }
        Ok(space)
    }

    /// How many runs the space holds.
    pub fn size(&self) -> u64 {
        let seeds = (self.to - self.from) as u64 + 1;
        let schedules = self.generate.as_ref().map_or(1, |g| g.len() as u64);
        self.axes
            .iter()
            .fold(seeds.saturating_mul(schedules), |n, a| {
                n.saturating_mul(a.values.len() as u64)
            })
    }

    /// Every run, the first axis outermost, the seeds innermost, and a `/2` space's schedules between them.
    pub fn points(&self) -> Vec<Point> {
        let mut out = Vec::new();
        let mut choices = vec![0usize; self.axes.len()];
        let mut index = 0;
        loop {
            let schedules: Vec<Option<usize>> = match &self.generate {
                Some(generate) => (0..generate.len()).map(Some).collect(),
                None => vec![None],
            };
            for schedule in schedules {
                for seed in self.from..=self.to {
                    index += 1;
                    out.push(Point {
                        index,
                        seed,
                        choices: choices.clone(),
                        schedule,
                    });
                }
            }
            // The last axis moves fastest.
            let mut i = self.axes.len();
            loop {
                if i == 0 {
                    return out;
                }
                i -= 1;
                choices[i] += 1;
                if choices[i] < self.axes[i].values.len() {
                    break;
                }
                choices[i] = 0;
            }
        }
    }

    /// A run's name: `<space>-r<k>`, `k` padded to the width of the largest number.
    pub fn run_name(&self, index: u64) -> String {
        let width = self.size().to_string().len();
        format!("{}-r{index:0width$}", self.name)
    }

    /// The labels of a point's axis values.
    pub fn labels(&self, point: &Point) -> Vec<String> {
        self.axes
            .iter()
            .zip(&point.choices)
            .map(|(a, &c)| a.labels[c].clone())
            .collect()
    }

    /// A run's schedule as text; `None` in a `/1` space.
    pub fn schedule(&self, point: &Point) -> Option<String> {
        let generate = self.generate.as_ref()?;
        Some(generate.label(point.schedule?))
    }

    /// A run's scenario file text. In a `/2` space, an error may be the schedule's.
    pub fn scenario(&self, point: &Point) -> Result<String> {
        let Json::Object(base) = &self.base else {
            unreachable!("checked when read")
        };
        let mut fields = vec![
            ("schema".to_string(), Json::str(crate::scenario::SCHEMA)),
            ("name".to_string(), Json::str(self.run_name(point.index))),
        ];
        let mut seeded = false;
        for (key, value) in base {
            if key == "description" {
                continue;
            }
            fields.push((key.clone(), value.clone()));
            if key == "scenario" {
                fields.push(("seed".to_string(), Json::int(point.seed)));
                seeded = true;
            }
        }
        if !seeded {
            fields.push(("seed".to_string(), Json::int(point.seed)));
        }
        let mut json = Json::Object(fields);
        for (axis, &choice) in self.axes.iter().zip(&point.choices) {
            set_path(&mut json, &axis.path, axis.values[choice].clone())?;
        }
        if let (Some(generate), Some(schedule)) = (&self.generate, point.schedule) {
            generate.place(schedule, &mut json)?;
        }
        let mut described = match json {
            Json::Object(f) => f,
            _ => unreachable!(),
        };
        let labels = self
            .axes
            .iter()
            .zip(self.labels(point))
            .map(|(a, l)| format!("{}={l}", a.name))
            .collect::<Vec<_>>()
            .join(" ");
        described.push((
            "description".to_string(),
            Json::str(format!(
                "Run {} of the space {} ({}): seed {}{}{}{}.",
                point.index,
                self.name,
                match point.schedule {
                    None => "ADR-0049",
                    Some(_) => "ADR-0066",
                },
                point.seed,
                if labels.is_empty() { "" } else { ", " },
                labels,
                self.schedule(point)
                    .map_or(String::new(), |s| format!(", events {s}"))
            )),
        ));
        Ok(Json::Object(described).pretty() + "\n")
    }
}

fn parse_axis(axis: &Json) -> Result<Axis> {
    let name = axis
        .get("name")
        .and_then(Json::as_str)
        .ok_or_else(|| crate::error::Error::Argument("An axis needs a name".into()))?;
    if !crate::experiment::valid_name(&name.replace('_', "-")) {
        return argument(format!("An axis name is lowercase words: {name}"));
    }
    let path_text = axis
        .get("path")
        .and_then(Json::as_str)
        .ok_or_else(|| crate::error::Error::Argument(format!("Axis {name} needs a path")))?;
    let path: Vec<String> = path_text.split('.').map(str::to_string).collect();
    if path.iter().any(String::is_empty) {
        return argument(format!(
            "Axis {name} has an empty key in its path {path_text}"
        ));
    }
    if ["schema", "name", "seed", "description"].contains(&path[0].as_str()) {
        return argument(format!("Axis {name} cannot set {}", path[0]));
    }
    let values = axis
        .get("values")
        .and_then(Json::as_array)
        .ok_or_else(|| crate::error::Error::Argument(format!("Axis {name} needs values")))?
        .to_vec();
    if values.is_empty() || values.len() > MAX_VALUES {
        return argument(format!("Axis {name} needs 1 to {MAX_VALUES} values"));
    }
    let labels: Vec<String> = match axis.get("labels") {
        Some(Json::Array(labels)) => {
            if labels.len() != values.len() {
                return argument(format!(
                    "Axis {name} has {} labels for {} values",
                    labels.len(),
                    values.len()
                ));
            }
            labels
                .iter()
                .map(|l| {
                    l.as_str()
                        .filter(|t| !t.is_empty())
                        .map(str::to_string)
                        .ok_or_else(|| {
                            crate::error::Error::Argument(format!("Axis {name}'s labels are text"))
                        })
                })
                .collect::<Result<_>>()?
        }
        Some(_) => return argument(format!("Axis {name}'s labels must be an array")),
        None => values
            .iter()
            .map(|v| match v {
                Json::Str(t) => Ok(t.clone()),
                Json::Int(i) => Ok(i.to_string()),
                Json::Bool(b) => Ok(b.to_string()),
                _ => argument(format!(
                    "Axis {name} has an array or object value: give it labels"
                )),
            })
            .collect::<Result<_>>()?,
    };
    for (i, label) in labels.iter().enumerate() {
        if labels[..i].contains(label) {
            return argument(format!("Axis {name} has two values labelled {label}"));
        }
    }
    if let Json::Object(fields) = axis {
        if let Some((key, _)) = fields
            .iter()
            .find(|(k, _)| !["name", "path", "values", "labels"].contains(&k.as_str()))
        {
            return argument(format!("Unknown key {key} in axis {name}"));
        }
    }
    Ok(Axis {
        name: name.to_string(),
        path,
        values,
        labels,
    })
}

/// Sets the value at a dotted path; every key but the last must name an object.
pub fn set_path(json: &mut Json, path: &[String], value: Json) -> Result<()> {
    let Some((last, parents)) = path.split_last() else {
        return argument("An empty path");
    };
    let mut node = json;
    for key in parents {
        let Json::Object(fields) = node else {
            return argument(format!("{} is not inside an object", path.join(".")));
        };
        let position = match fields.iter().position(|(k, _)| k == key) {
            Some(i) => i,
            None => {
                fields.push((key.clone(), Json::Object(Vec::new())));
                fields.len() - 1
            }
        };
        node = &mut fields[position].1;
    }
    let Json::Object(fields) = node else {
        return argument(format!("{} is not inside an object", path.join(".")));
    };
    match fields.iter_mut().find(|(k, _)| k == last) {
        Some((_, slot)) => *slot = value,
        None => fields.push((last.clone(), value)),
    }
    Ok(())
}

/// What one run of a space showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub point: Point,
    pub run: String,
    pub labels: Vec<String>,
    pub verdict: String,
    pub invariant_violations: usize,
    pub hypothesis_violations: usize,
    pub found: bool,
    pub failing: Vec<String>,
    pub trace_sha256: String,
    /// Each check of the run and whether it examined anything.
    pub exercised: Vec<(String, bool)>,
    pub strikes: BTreeSet<Strike>,
}

impl Outcome {
    pub fn of(
        space: &Space,
        point: &Point,
        report: &InvariantReport,
        trace_sha256: &str,
        strikes: Vec<Strike>,
    ) -> Outcome {
        let failing = report
            .checks
            .iter()
            .filter(|c| !c.violations.is_empty())
            .filter(|c| c.kind == INVARIANT || c.kind == HYPOTHESIS)
            .map(|c| c.id.to_string())
            .collect();
        Outcome {
            point: point.clone(),
            run: space.run_name(point.index),
            labels: space.labels(point),
            verdict: report.verdict().to_string(),
            invariant_violations: report.violations(),
            hypothesis_violations: report.hypothesis_violations(),
            found: space.target.found(report),
            failing,
            trace_sha256: trace_sha256.to_string(),
            exercised: report
                .checks
                .iter()
                .filter(|c| c.kind == INVARIANT || c.kind == HYPOTHESIS)
                .map(|c| (c.id.to_string(), c.status() != "not_exercised"))
                .collect(),
            strikes: strikes.into_iter().collect(),
        }
    }
}

/// One row per run.
pub fn runs_table(space: &Space, outcomes: &[Outcome]) -> Result<ResultTable> {
    let mut columns = vec!["run".to_string(), "seed".to_string()];
    columns.extend(space.axes.iter().map(|a| a.name.clone()));
    if space.generate.is_some() {
        columns.push("schedule".into());
    }
    columns.extend(
        [
            "verdict",
            "invariant_violations",
            "hypothesis_violations",
            "found",
            "failing_checks",
            "trace_sha256",
        ]
        .map(String::from),
    );
    let rows = outcomes
        .iter()
        .map(|o| {
            let mut row = vec![o.run.clone(), o.point.seed.to_string()];
            row.extend(o.labels.iter().cloned());
            row.extend(space.schedule(&o.point));
            row.extend([
                o.verdict.clone(),
                o.invariant_violations.to_string(),
                o.hypothesis_violations.to_string(),
                u8::from(o.found).to_string(),
                o.failing.join(";"),
                o.trace_sha256.clone(),
            ]);
            row
        })
        .collect();
    ResultTable::new(columns, rows)
}

/// One cell of a space: the runs that share every axis value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub labels: Vec<String>,
    pub runs: usize,
    pub found: usize,
    pub first_found_seed: Option<i64>,
    pub runs_to_first_found: Option<usize>,
    pub failing: BTreeMap<String, usize>,
}

/// The cells in run order, with their measures.
pub fn cells(outcomes: &[Outcome]) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::new();
    for o in outcomes {
        if out.last().map(|c| &c.labels) != Some(&o.labels) {
            out.push(Cell {
                labels: o.labels.clone(),
                runs: 0,
                found: 0,
                first_found_seed: None,
                runs_to_first_found: None,
                failing: BTreeMap::new(),
            });
        }
        let cell = out.last_mut().expect("just pushed");
        cell.runs += 1;
        if o.found {
            cell.found += 1;
            if cell.first_found_seed.is_none() {
                cell.first_found_seed = Some(o.point.seed);
                cell.runs_to_first_found = Some(cell.runs);
            }
        }
        for id in &o.failing {
            *cell.failing.entry(id.clone()).or_insert(0) += 1;
        }
    }
    out
}

/// One row per cell: the benchmark's measures.
pub fn cells_table(space: &Space, cells: &[Cell]) -> Result<ResultTable> {
    let mut columns: Vec<String> = space.axes.iter().map(|a| a.name.clone()).collect();
    columns.extend(
        [
            "runs",
            "found",
            "found_share",
            "first_found_seed",
            "runs_to_first_found",
            "failing_checks",
        ]
        .map(String::from),
    );
    let rows = cells
        .iter()
        .map(|c| {
            let mut row = c.labels.clone();
            row.extend([
                c.runs.to_string(),
                c.found.to_string(),
                crate::core::two_decimals(c.found as f64 / c.runs as f64),
                c.first_found_seed.map_or(String::new(), |s| s.to_string()),
                c.runs_to_first_found
                    .map_or(String::new(), |r| r.to_string()),
                c.failing
                    .iter()
                    .map(|(id, n)| format!("{id}:{n}"))
                    .collect::<Vec<_>>()
                    .join(";"),
            ]);
            row
        })
        .collect();
    ResultTable::new(columns, rows)
}

#[cfg(test)]
mod tests;

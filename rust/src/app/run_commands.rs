//! The run-file commands (ADR-0039), ported from Java's `RunCommands`: `record` writes run files from a lab script or
//! from a plan's runs, `replay` replays them from their data and compares, and `replay-check` does both for every run
//! of a plan in one process and measures EXP-0043. The laboratory's own `lab FILE.run` and `out=FILE` stay Java's,
//! with the window. File I/O stays here and in [`super::files`].

use super::catalog::{self, SCRIPT_PREFIX};
use super::experiments::{self, Loaded};
use super::files;
use super::raft;
use super::run_file::{lab_name, Provenance, RunFile};
use crate::consensus::Raft;
use crate::error::{argument, Error, Result};
use crate::experiment::{
    group_columns, metrics, run_columns, ExperimentPlan, Metric, ResultTable, RunMetrics, RunSpec,
    Scenario, ScenarioRun,
};
use crate::lab::{script as lab_script, LabScript, LabSession, LabSetup};
use crate::network::Control;
use crate::simulation::SplitMix64;
use std::collections::BTreeMap;

/// The measures of `replay-check`, after a run's identity columns. The last three are 0 or 1 so that a group's
/// summary counts its runs with a control given ahead and those without, and how many of each replay differently at
/// the controls' ticks.
pub const MEASURES: [&str; 15] = [
    "end_tick",
    "controls",
    "given_ahead",
    "trace_lines",
    "file_bytes",
    "digest_bytes",
    "match",
    "metrics_equal",
    "naive_match",
    "lab_match",
    "corrupted",
    "refused",
    "ahead",
    "ahead_and_differs",
    "none_and_differs",
];
/// Each run's file is corrupted this many times, one byte each, and every corruption must be refused.
pub const CORRUPTIONS: usize = 8;
/// The key of the corruption streams; each run's stream is keyed by it and the run's number in the plan.
pub const CORRUPTION_KEY: i64 = 39;
/// The suffix of a run file's name.
pub const SUFFIX: &str = ".run";

/// What `record` writes: the trace with its SHA-256, or the SHA-256 alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trace {
    Full,
    Digest,
}

/// One run of a plan, executed: its scenario name, the run, and, for a lab script, the lab header that built it.
pub struct Executed {
    pub name: String,
    pub lab: Option<LabSetup>,
    pub run: ScenarioRun,
}

impl Executed {
    pub fn file(&self, provenance: &Provenance, with_trace: bool) -> Result<RunFile> {
        RunFile::of_setup(
            &self.name,
            self.lab.clone(),
            &self.run.cluster,
            provenance,
            with_trace,
        )
    }
}

/// Every scenario of a plan, by name, with the script of a `script:` scenario.
pub struct Scenarios {
    named: BTreeMap<String, (Scenario, Option<LabScript>)>,
}

impl Scenarios {
    /// The demos the plan names and its scripts, as the loaded plan read them.
    pub fn of(loaded: &Loaded) -> Result<Scenarios> {
        let mut demos: BTreeMap<String, Scenario> = catalog::demos()?
            .into_iter()
            .map(|scenario| (scenario.name.clone(), scenario))
            .collect();
        let mut named = BTreeMap::new();
        for name in &loaded.plan.scenarios {
            if name.starts_with(SCRIPT_PREFIX) {
                let Some(input) = loaded.inputs.iter().find(|input| input.scenario == *name) else {
                    return argument(format!("Unknown scenario {name}"));
                };
                let script = LabScript::parse(&input.text)?;
                named.insert(
                    name.clone(),
                    (catalog::script(name, script.clone())?, Some(script)),
                );
            } else if let Some(demo) = demos.remove(name) {
                named.insert(name.clone(), (demo, None));
            } else {
                return argument(format!("Unknown scenario {name}"));
            }
        }
        Ok(Scenarios { named })
    }

    /// Executes one run of a plan as `experiment` does: a demo through the catalog, a lab script through a
    /// laboratory session, so that its file carries the lab header.
    pub fn execute(&self, spec: &RunSpec) -> Result<Executed> {
        let Some((scenario, script)) = self.named.get(&spec.scenario) else {
            return argument(format!("Unknown scenario {}", spec.scenario));
        };
        let shape = spec.cluster.as_ref().unwrap_or(&scenario.shape);
        if let Some(script) = script {
            let session = LabSession::replay(&catalog::on_run(
                &spec.scenario,
                script,
                spec.conditions()?,
                shape,
            )?)?;
            let events = session.events();
            let lab = session.setup().clone();
            return Ok(Executed {
                name: spec.scenario.clone(),
                lab: Some(lab),
                run: ScenarioRun {
                    cluster: session.into_cluster(),
                    events,
                },
            });
        }
        Ok(Executed {
            name: spec.scenario.clone(),
            lab: None,
            run: (scenario.body)(spec.conditions()?, shape)?,
        })
    }
}

// ---- record ----

/// What `record` reads, checked before anything runs: a lab script, or a plan with its scenarios.
pub enum Recordable {
    Script(LabScript),
    Plan(Box<Loaded>),
}

/// What `record` can check before anything runs (Java's build audit, B28-m3): the input can be read and parsed, a lab
/// script takes no `scenario=` or `seed=`, and a plan's choice names at least one of its runs.
pub fn check_record(input: &str, scenario: Option<&str>, seed: Option<i64>) -> Result<Recordable> {
    let text = files::read_file(input)?;
    if text.starts_with(&format!("# {}", lab_script::SCHEMA)) {
        if scenario.is_some() || seed.is_some() {
            return argument("scenario= and seed= choose runs of a plan, not of a lab script");
        }
        return Ok(Recordable::Script(LabScript::parse(&text)?));
    }
    let loaded = experiments::open(input)?;
    let chosen = loaded
        .plan
        .runs()
        .iter()
        .any(|spec| chosen(spec, scenario, seed));
    if !chosen {
        return argument(format!("No run of plan {} matches", loaded.plan.name));
    }
    Ok(Recordable::Plan(Box::new(loaded)))
}

fn chosen(spec: &RunSpec, scenario: Option<&str>, seed: Option<i64>) -> bool {
    scenario.is_none_or(|name| name == spec.scenario) && seed.is_none_or(|seed| seed == spec.seed)
}

/// Writes run files: for a lab script, its run to `out`, with its trace unless `trace` says otherwise; for a plan,
/// every run (or those of `scenario` and `seed`) into the directory `out`, as `NAME-NNNNN.run` numbered in plan
/// order, with the trace's SHA-256 alone unless `trace` says otherwise. Returns the lines to print.
pub fn record(
    input: &Recordable,
    out: &str,
    trace: Option<Trace>,
    scenario: Option<&str>,
    seed: Option<i64>,
    provenance: &Provenance,
) -> Result<Vec<String>> {
    let out = files::normalize(out);
    let loaded = match input {
        Recordable::Script(script) => {
            let with_trace = trace.unwrap_or(Trace::Full) == Trace::Full;
            let session = LabSession::replay(script)?;
            let file =
                RunFile::of_lab(&lab_name(&script.setup)?, &session, provenance, with_trace)?;
            files::write_text(&out, &file.format()?)?;
            return Ok(vec![format!(
                "# wrote {out} ({} calls, {} trace lines)",
                file.controls.len(),
                file.trace_lines
            )]);
        }
        Recordable::Plan(loaded) => loaded,
    };
    let with_trace = trace.unwrap_or(Trace::Digest) == Trace::Full;
    let plan = &loaded.plan;
    let scenarios = Scenarios::of(loaded)?;
    let mut written = 0;
    let mut bytes = 0;
    for (number, spec) in plan.runs().iter().enumerate() {
        if !chosen(spec, scenario, seed) {
            continue;
        }
        let formatted = scenarios
            .execute(spec)?
            .file(provenance, with_trace)?
            .format()?;
        let file = format!("{out}/{}-{:05}{SUFFIX}", plan.name, number + 1);
        files::write_text(&file, &formatted)?;
        bytes += formatted.len();
        written += 1;
    }
    if written == 0 {
        return argument(format!("No run of plan {} matches", plan.name));
    }
    Ok(vec![format!(
        "# wrote {written} run files of plan {} into {out} ({bytes} bytes)",
        plan.name
    )])
}

// ---- replay ----

/// What a replay printed and how it ended: 0 for a match, 1 for a mismatch or a stop.
pub struct Outcome {
    pub lines: Vec<String>,
    pub status: i32,
}

/// Replays one run file and prints the run as `script` does (its trace, footer, and the final state of every
/// server), then `# replay` and the comparison; or, for a directory, replays every `.run` file in it in name order,
/// one line each, and a summary.
pub fn replay(path: &str, current: &Provenance) -> Result<Outcome> {
    let path = files::normalize(path);
    if std::path::Path::new(&path).is_dir() {
        let files = run_files(&path)?;
        let parsed = parse_all(&path)?;
        let mut lines = Vec::new();
        let mut matches = 0;
        for ((name, _), file) in files.iter().zip(&parsed) {
            let replayed = file.replay()?;
            if file.matches(&replayed) {
                matches += 1;
            }
            lines.push(format!(
                "{name} {}; {}",
                file.compare(&replayed),
                file.written_by(current)
            ));
        }
        lines.push(format!(
            "# replay {matches} of {} files matched",
            files.len()
        ));
        let status = if matches == files.len() { 0 } else { 1 };
        return Ok(Outcome { lines, status });
    }
    let file = parse(&path)?;
    let replayed = file.replay()?;
    let mut lines = raft::body(
        &file.name,
        &replayed.cluster,
        replayed.cluster.network().events(),
    )?;
    lines.push(format!(
        "# replay {}; {}",
        file.compare(&replayed),
        file.written_by(current)
    ));
    let status = if file.matches(&replayed) { 0 } else { 1 };
    Ok(Outcome { lines, status })
}

/// The `.run` files in `directory`, by name and path, in name order; refused if there is none.
pub fn run_files(directory: &str) -> Result<Vec<(String, String)>> {
    let listed = std::fs::read_dir(directory).map_err(|error| {
        Error::Argument(format!(
            "Cannot list {directory}: {}",
            reason(&error, directory)
        ))
    })?;
    let mut files = Vec::new();
    for entry in listed {
        let entry = entry.map_err(|error| {
            Error::Argument(format!(
                "Cannot list {directory}: {}",
                reason(&error, directory)
            ))
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(SUFFIX) {
            files.push((name.clone(), format!("{directory}/{name}")));
        }
    }
    files.sort();
    if files.is_empty() {
        return argument(format!("No {SUFFIX} file in {directory}"));
    }
    Ok(files)
}

fn reason(error: &std::io::Error, path: &str) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => path.to_string(),
        _ => error.to_string(),
    }
}

/// Every run file in `directory`, read and parsed in name order; the first that cannot be is refused.
pub fn parse_all(directory: &str) -> Result<Vec<RunFile>> {
    run_files(directory)?
        .iter()
        .map(|(_, file)| parse(file))
        .collect()
}

/// Reads and parses a run file; any problem is invalid input: one it cannot read, or with the line refused.
pub fn parse(file: &str) -> Result<RunFile> {
    let file = files::normalize(file);
    let text = files::read_file(&file)?;
    RunFile::parse(&text).map_err(|refused| match refused {
        Error::Argument(message) => Error::Argument(format!("Refused {file}: {message}")),
        other => other,
    })
}

// ---- replay-check (EXP-0043) ----

/// What `replay-check` finds for a plan: one row of [`MEASURES`] per run, and the run table the replayed runs give,
/// exactly as `experiment` writes the plan's run table.
pub struct Checked {
    pub measures: ResultTable,
    pub replayed_runs: ResultTable,
}

/// Every run of the plan, in plan order, executed as `experiment` does, written as a run file with its trace, read
/// back from the text, and replayed from its data; then replayed with every control given at its own tick, compared
/// with the laboratory's own replay for a lab script, and corrupted [`CORRUPTIONS`] times.
pub fn checked(loaded: &Loaded) -> Result<Checked> {
    let plan = &loaded.plan;
    let scenarios = Scenarios::of(loaded)?;
    let mut columns = run_columns(plan);
    columns.extend(MEASURES.iter().map(|measure| measure.to_string()));
    let measured = metrics(plan);
    let mut replayed_columns = run_columns(plan);
    replayed_columns.extend(measured.iter().map(|metric| metric.column().to_string()));
    let mut rows = Vec::new();
    let mut replayed_rows = Vec::new();
    let none = Provenance::unknown();
    for (number, spec) in plan.runs().iter().enumerate() {
        let executed = scenarios.execute(spec)?;
        let mut identity = vec![spec.scenario.clone()];
        if let Some(cluster) = &spec.cluster {
            identity.extend(cluster.cells());
        }
        identity.extend([
            spec.seed.to_string(),
            spec.variation.jitter.to_string(),
            spec.variation.loss.to_string(),
        ]);
        if let Some(drift) = spec.variation.drift {
            identity.push(drift.to_string());
        }
        let (measures, replayed) = measure(&executed, &none, number as i64 + 1)?;
        let mut row = identity.clone();
        row.extend(measures);
        rows.push(row);
        let mut replayed_row = identity;
        replayed_row.extend(measured.iter().map(|metric| {
            replayed
                .get(*metric)
                .map_or(String::new(), |value| value.to_string())
        }));
        replayed_rows.push(replayed_row);
    }
    Ok(Checked {
        measures: ResultTable::new(columns, rows)?,
        replayed_runs: ResultTable::new(replayed_columns, replayed_rows)?,
    })
}

/// The measures of one executed run, in [`MEASURES`] order, and the replayed run's metrics; `number` keys its
/// corruption stream.
pub fn measure(
    executed: &Executed,
    provenance: &Provenance,
    number: i64,
) -> Result<(Vec<String>, RunMetrics)> {
    let written = executed.file(provenance, true)?;
    let text = written.format()?;
    let file = RunFile::parse(&text)?;
    let replay = file.replay()?;
    let matched = file.matches(&replay);
    let before = RunMetrics::of(&executed.run)?;
    let events = replay.cluster.network().events();
    let after = RunMetrics::of(&ScenarioRun {
        cluster: replay.cluster,
        events,
    })?;
    let metrics_equal = Metric::ALL
        .iter()
        .all(|metric| before.get(*metric) == after.get(*metric));
    let naive = file.matches(&file.replay_at_their_ticks()?);
    let lab = if file.lab.is_some() {
        flag(file.lab_digest(&file.lab_script()?)? == file.trace_digest).to_string()
    } else {
        String::new()
    };
    let ahead = given_ahead(&file.controls);
    let mut refused = 0;
    let mut corruption = SplitMix64::stream(CORRUPTION_KEY, &[number]);
    let bytes = text.as_bytes();
    for _ in 0..CORRUPTIONS {
        let mut changed = bytes.to_vec();
        let at = corruption.next_bounded(changed.len() as i64)? as usize;
        // Any other printable character or a line break, drawn uniformly: 95 printable ASCII and '\n', less one.
        let choice = corruption.next_bounded(95)? as u8;
        let mut replacement = if choice == 94 { b'\n' } else { b' ' + choice };
        if replacement == changed[at] {
            replacement = if changed[at] == b'~' { b'\n' } else { b'~' };
        }
        changed[at] = replacement;
        match RunFile::parse(&String::from_utf8_lossy(&changed)) {
            Ok(_) => {}
            Err(Error::Argument(_)) => refused += 1,
            Err(other) => return Err(other),
        }
    }
    let digest_bytes = file.without_trace().format()?.len();
    let measures = vec![
        file.end.to_string(),
        file.controls.len().to_string(),
        ahead.to_string(),
        file.trace_lines.to_string(),
        bytes.len().to_string(),
        digest_bytes.to_string(),
        flag(matched).into(),
        flag(metrics_equal).into(),
        flag(naive).into(),
        lab,
        CORRUPTIONS.to_string(),
        refused.to_string(),
        flag(ahead > 0).into(),
        flag(ahead > 0 && !naive).into(),
        flag(ahead == 0 && !naive).into(),
    ];
    Ok((measures, after))
}

/// The controls whose replay at their own tick may differ from the run (ADR-0039, item 11; EXP-0043's control): one
/// given two or more ticks before the tick it takes effect, or one tick before when a control for the tick it was
/// given at still had to run after it: one in its gap of calls, or in a later gap while the clock read that tick
/// (before any run, the nodes' starts at tick 0 play that part).
pub fn given_ahead(controls: &[Control<Raft>]) -> u64 {
    let mut ahead = 0;
    let mut run = 0;
    let mut ran = false;
    let mut gap = 0;
    for (i, control) in controls.iter().enumerate() {
        if let Control::Run(to) = control {
            run = to.ticks();
            ran = true;
            gap = i + 1;
            continue;
        }
        let at = control.at().ticks();
        if at >= run + 2 || (at == run + 1 && (!ran || control_for(controls, gap, run))) {
            ahead += 1;
        }
    }
    ahead
}

/// True when a control for tick `tick` is given from index `from` on while the clock still reads it: in that gap or
/// a later one at the same tick, before a run past it.
fn control_for(controls: &[Control<Raft>], from: usize, tick: u64) -> bool {
    for call in &controls[from..] {
        if let Control::Run(to) = call {
            if to.ticks() > tick {
                return false;
            }
        } else if call.at().ticks() == tick {
            return true;
        }
    }
    false
}

fn flag(value: bool) -> &'static str {
    if value {
        "1"
    } else {
        "0"
    }
}

/// The summary of the measures per group, as `report` summarizes a run table.
pub fn summary(plan: &ExperimentPlan, measures: &ResultTable) -> Result<ResultTable> {
    let keys = group_columns(plan);
    let measured: Vec<String> = MEASURES.iter().map(|measure| measure.to_string()).collect();
    measures.summary(&keys, &measured)
}

#[cfg(test)]
#[path = "run_commands_tests.rs"]
mod tests;

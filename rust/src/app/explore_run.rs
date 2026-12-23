//! `explore SPACE DIR` and `minimize SCENARIO DIR [check=ID]` (ADR-0049): the runs and the files; the space, the
//! tables, and the reductions are in [`crate::exploration`].

use super::files;
use super::run_file::Provenance;
use super::scenario_run::{self, open_text, Opened};
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::bundle::{Artifact, Bundle, Runs, SCENARIO_FILE_KIND};
use crate::evidence::Json;
use crate::experiment::ResultTable;
use crate::exploration::coverage::{self, Skipped};
use crate::exploration::minimize::{self, Minimized};
use crate::exploration::{self, Outcome, Point, Space};
use crate::provenance::BuildProvenance;
use crate::scenario::report::{InvariantReport, HYPOTHESIS, INVARIANT};
use crate::target;
use std::collections::BTreeSet;
use std::path::Path;

fn table(path: String, kind: &'static str, header: &str, table: &ResultTable) -> Artifact {
    Artifact {
        path,
        kind,
        content: format!("{header}\n{}", table.to_csv()).into_bytes(),
        facts: vec![("rows".into(), Json::int(table.rows().len() as u64))],
    }
}

fn file_json(file: &str, text: &str) -> Json {
    let name = Path::new(file)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Json::object([
        ("file", Json::str(name)),
        ("bytes", Json::int(text.len() as u64)),
        ("sha256", Json::str(sha256::hex_digest(text.as_bytes()))),
        ("text", Json::str(text)),
    ])
}

fn run_report(opened: &Opened) -> Result<(InvariantReport, String)> {
    let outputs = opened.scenario.run(&Provenance::unknown())?;
    Ok((outputs.report, outputs.trace_sha256))
}

/// An event that is invalid wherever it is placed is a mistake in the file, such as a worker the scenario does not have,
/// so it is refused. Skipping it would report a space without it as explored.
fn refuse_useless_events(
    space: &Space,
    valid: &[(Point, String)],
    skipped: &[(Point, Skipped)],
) -> Result<()> {
    let Some(generate) = &space.generate else {
        return Ok(());
    };
    let kinds = |p: &Point| p.schedule.map_or(Vec::new(), |s| generate.kinds(s));
    let useful: BTreeSet<String> = valid.iter().flat_map(|(p, _)| kinds(p)).collect();
    for (point, skipped) in skipped {
        if let [kind] = &kinds(point)[..] {
            if !useful.contains(kind) {
                return Err(Error::Argument(format!(
                    "{kind} is invalid at every tick: {}",
                    skipped.reason
                )));
            }
        }
    }
    Ok(())
}

/// `explore SPACE DIR`: every run of the space, its tables, and the found runs it keeps.
pub fn explore(space_file: &str, directory: &str, build: &BuildProvenance) -> Result<Vec<String>> {
    let text = files::read_text("space", space_file)?;
    let space = Space::parse(&text)?;
    let points = space.points();
    // Every scenario is read before anything runs: one invalid run refuses the whole space. A generated schedule is not
    // the author's own, so an invalid one is skipped and counted, as long as the same run without events is valid.
    let mut scenarios = Vec::with_capacity(points.len());
    let mut skipped = Vec::new();
    for point in points {
        let named = |e: Error| {
            let run = space.run_name(point.index);
            Error::Argument(format!("Run {run} of the space: {e}"))
        };
        let read = |point: &Point| {
            let scenario = space.scenario(point)?;
            open_text(space_file, scenario.clone()).map_err(named)?;
            Ok(scenario)
        };
        match read(&point) {
            Ok(scenario) => scenarios.push((point, scenario)),
            Err(refused) => {
                let Some(schedule) = space.schedule(&point) else {
                    return Err(refused);
                };
                let mut plain = point.clone();
                plain.schedule = None;
                read(&plain)?;
                let run = space.run_name(point.index);
                let reason = refused.to_string();
                skipped.push((
                    point,
                    Skipped {
                        run,
                        schedule,
                        reason,
                    },
                ));
            }
        }
    }
    refuse_useless_events(&space, &scenarios, &skipped)?;
    let mut outcomes = Vec::with_capacity(scenarios.len());
    for (point, scenario) in &scenarios {
        let outputs = open_text(space_file, scenario.clone())?
            .scenario
            .run(&Provenance::unknown())?;
        let trace = &outputs.trace_sha256;
        outcomes.push(Outcome::of(
            &space,
            point,
            &outputs.report,
            trace,
            outputs.strikes,
        ));
    }
    let cells = exploration::cells(&outcomes);
    let header = build.line(&space.name, outcomes.len());
    let mut artifacts = vec![
        table(
            format!("{}-runs.csv", space.name),
            "exploration-runs-table",
            &header,
            &exploration::runs_table(&space, &outcomes)?,
        ),
        table(
            format!("{}-cells.csv", space.name),
            "exploration-cells-table",
            &header,
            &exploration::cells_table(&space, &cells)?,
        ),
    ];
    if space.generate.is_some() {
        artifacts.push(table(
            format!("{}-coverage.csv", space.name),
            "exploration-coverage-table",
            &header,
            &coverage::table(&space, &outcomes, skipped.len())?,
        ));
        artifacts.push(table(
            format!("{}-skipped.csv", space.name),
            "exploration-skipped-table",
            &header,
            &coverage::skipped_table(skipped.iter().map(|(_, s)| s))?,
        ));
    }
    // The first `keep` found runs of each cell, in run order.
    let mut kept_in_cell: Vec<(Vec<String>, usize)> = Vec::new();
    for (outcome, (_, scenario)) in outcomes.iter().zip(&scenarios) {
        if !outcome.found {
            continue;
        }
        let count = match kept_in_cell.iter_mut().find(|(l, _)| *l == outcome.labels) {
            Some((_, n)) => n,
            None => {
                kept_in_cell.push((outcome.labels.clone(), 0));
                &mut kept_in_cell.last_mut().expect("just pushed").1
            }
        };
        if *count < space.keep {
            *count += 1;
            artifacts.push(Artifact {
                path: format!("{}.json", outcome.run),
                kind: SCENARIO_FILE_KIND,
                content: scenario.clone().into_bytes(),
                facts: vec![
                    ("seed".into(), Json::int(outcome.point.seed)),
                    (
                        "failing_checks".into(),
                        Json::str(outcome.failing.join(";")),
                    ),
                ],
            });
        }
    }
    let found = outcomes.iter().filter(|o| o.found).count();
    let mut measured: Vec<(String, Json)> = [
        ("measured", Json::Bool(true)),
        ("target", Json::str(space.target.word())),
        ("found", Json::int(found as u64)),
        (
            "invariant_violation_runs",
            Json::int(
                outcomes
                    .iter()
                    .filter(|o| o.invariant_violations > 0)
                    .count() as u64,
            ),
        ),
    ]
    .map(|(key, value)| (key.to_string(), value))
    .to_vec();
    if let Some(generate) = &space.generate {
        for (key, count) in [
            ("combinations", generate.combinations),
            ("schedules", generate.len() as u64),
            ("skipped_runs", skipped.len() as u64),
        ] {
            measured.push((key.into(), Json::int(count)));
        }
    }
    let invariants = Json::Object(measured);
    let bundle = Bundle {
        command: "explore",
        experiment: space.name.clone(),
        identity: Json::object([
            ("command", Json::str("explore")),
            ("space_file", file_json(space_file, &text)),
            ("target", Json::str(space.target.word())),
            (
                "order",
                Json::str(if space.generate.is_some() {
                    "the first axis outermost, then each later axis, then the schedules with fewer events first, the seeds innermost (ADR-0066)"
                } else {
                    "the first axis outermost, then each later axis, the seeds innermost (ADR-0049)"
                }),
            ),
        ]),
        runs: Runs {
            expected: scenarios.len(),
            completed: outcomes.len(),
            failed: 0,
            cancelled: 0,
        },
        invariants,
        rendering: Json::Null,
        artifacts,
        build: build.clone(),
        executable: crate::provenance::executable_digest(),
    };
    let manifest = bundle.commit(Path::new(directory))?;
    let dir = Path::new(directory);
    let mut lines: Vec<String> = bundle
        .artifacts
        .iter()
        .map(|a| format!("wrote {}", dir.join(&a.path).display()))
        .collect();
    lines.push(format!("wrote {} (evidence manifest)", manifest.display()));
    for cell in &cells {
        let labels = space
            .axes
            .iter()
            .zip(&cell.labels)
            .map(|(a, l)| format!("{}={l}", a.name))
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(format!(
            "# {}{}found {} in {} of {} runs{}",
            labels,
            if labels.is_empty() { "" } else { ": " },
            space.target.word(),
            cell.found,
            cell.runs,
            cell.first_found_seed
                .map_or(String::new(), |s| format!(", first at seed {s}")),
        ));
    }
    if let Some(generate) = &space.generate {
        lines.push(format!(
            "# {} combinations, {} tried as schedules, {} runs skipped as invalid; {} distinct traces; coverage is not correctness",
            generate.combinations,
            generate.len(),
            skipped.len(),
            coverage::distinct_traces(&outcomes)
        ));
    }
    lines.push(format!(
        "# explored {} runs: {found} found {}; simulated results, not measurements",
        outcomes.len(),
        space.target.word()
    ));
    Ok(lines)
}

/// The check `minimize` keeps failing: the one named, or the first with violations, invariants before hypotheses.
fn target_check(report: &InvariantReport, named: Option<&str>) -> Result<String> {
    if let Some(id) = named {
        if !report.checks.iter().any(|c| c.id == id) {
            return Err(Error::Argument(format!("The report has no check {id}")));
        }
        if exploration::target_violations(report, id) == 0 {
            return Err(Error::Argument(format!(
                "{id} has no violation in this run: there is nothing to keep failing"
            )));
        }
        return Ok(id.to_string());
    }
    for kind in [INVARIANT, HYPOTHESIS] {
        if let Some(check) = report
            .checks
            .iter()
            .find(|c| c.kind == kind && !c.violations.is_empty())
        {
            return Ok(check.id.to_string());
        }
    }
    Err(Error::Argument(
        "No check has a violation in this run: there is nothing to minimize".into(),
    ))
}

/// `minimize SCENARIO DIR [check=ID]`.
pub fn minimize(
    file: &str,
    directory: &str,
    check: Option<&str>,
    passes: usize,
    build: &BuildProvenance,
) -> Result<Vec<String>> {
    let opened = scenario_run::open(file)?;
    let system = target::ALL.of_scenario(&opened.text)?;
    let sets = system.reductions();
    let Some(&round) = passes.checked_sub(1).and_then(|i| sets.get(i)) else {
        return Err(Error::Argument(format!(
            "passes must be 1 to {} for {}, not {passes}",
            sets.len(),
            system.title()
        )));
    };
    let name = opened.scenario.name().to_string();
    let (report, _) = run_report(&opened)?;
    let target = target_check(&report, check)?;
    let original = Json::parse(&opened.text)?;
    let min_name = format!("{name}-min");
    let Minimized {
        scenario,
        steps,
        budget_spent,
    } = minimize::minimize(
        system,
        round,
        original.clone(),
        minimize::BUDGET,
        |candidate| {
            let text = candidate.pretty();
            let opened = open_text(file, text).map_err(|e| e.to_string())?;
            let (report, _) = run_report(&opened).map_err(|e| e.to_string())?;
            Ok(exploration::target_violations(&report, &target))
        },
    );
    // The result, renamed and described.
    let Json::Object(fields) = scenario.clone() else {
        return Err(Error::State("A scenario is an object".into()));
    };
    let mut renamed = Vec::new();
    for (key, value) in fields {
        match key.as_str() {
            "name" => renamed.push((key, Json::str(&min_name))),
            "description" => {}
            _ => renamed.push((key, value)),
        }
    }
    renamed.push((
        "description".into(),
        Json::str(format!(
            "Minimized from {name} by chronos minimize{} (ADR-0049): {target} still fails with the same seed.{}",
            if passes > 1 { format!(" passes={passes}") } else { String::new() },
            if budget_spent { " The budget ran out; it may shrink further." } else { "" }
        )),
    ));
    let text = Json::Object(renamed).pretty() + "\n";
    let final_opened = open_text(&format!("{min_name}.json"), text.clone())?;
    let (final_report, _) = run_report(&final_opened)?;
    let left = exploration::target_violations(&final_report, &target);
    if left == 0 {
        return Err(Error::State(format!(
            "The minimized scenario no longer fails {target}"
        )));
    }
    let rows = steps
        .iter()
        .map(|s| {
            vec![
                s.step.to_string(),
                s.pass.to_string(),
                s.change.clone(),
                s.result.to_string(),
                s.violations.to_string(),
            ]
        })
        .collect();
    let steps_table = ResultTable::new(
        ["step", "pass", "change", "result", "target_violations"]
            .map(String::from)
            .to_vec(),
        rows,
    )?;
    let kept = steps.iter().filter(|s| s.result == "kept").count();
    let mut identity = vec![
        ("command", Json::str("minimize")),
        ("scenario_file", file_json(file, &opened.text)),
        ("target", Json::str(&target)),
        ("budget", Json::int(minimize::BUDGET as u64)),
    ];
    // Results of the first set are recorded without it (EXP-0046), and stay as they are.
    if passes > 1 {
        identity.push(("passes", Json::int(passes as u64)));
    }
    let bundle = Bundle {
        command: "minimize",
        experiment: min_name.clone(),
        identity: Json::Object(
            identity
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        ),
        runs: Runs {
            expected: steps.len(),
            completed: steps.len(),
            failed: 0,
            cancelled: 0,
        },
        invariants: Json::object([
            ("measured", Json::Bool(true)),
            ("target", Json::str(&target)),
            ("target_violations", Json::int(left as u64)),
            ("kept", Json::int(kept as u64)),
            ("budget_spent", Json::Bool(budget_spent)),
        ]),
        rendering: Json::Null,
        artifacts: vec![
            table(
                format!("{min_name}-steps.csv"),
                "minimize-steps-table",
                &build.line(&min_name, steps.len()),
                &steps_table,
            ),
            Artifact {
                path: format!("{min_name}.json"),
                kind: SCENARIO_FILE_KIND,
                content: text.clone().into_bytes(),
                facts: vec![("target".into(), Json::str(&target))],
            },
        ],
        build: build.clone(),
        executable: crate::provenance::executable_digest(),
    };
    let manifest = bundle.commit(Path::new(directory))?;
    let dir = Path::new(directory);
    let mut lines = vec![
        format!(
            "wrote {}",
            dir.join(format!("{min_name}-steps.csv")).display()
        ),
        format!("wrote {}", dir.join(format!("{min_name}.json")).display()),
        format!("wrote {} (evidence manifest)", manifest.display()),
    ];
    let written = scenario_run::run(&final_opened, directory, build)?;
    lines.extend(written.lines);
    lines.push(format!("# target: {target}"));
    let size = |json: &Json| {
        let mut size = minimize::size(json);
        if passes > 1 {
            size = format!("{size} {}", system.size(json));
        }
        size
    };
    lines.push(format!("# before: {}", size(&original)));
    lines.push(format!("# after:  {}", size(&scenario)));
    lines.push(format!(
        "# {} candidate runs, {kept} kept; {target} still fails ({left} violations) with seed {}{}",
        steps.len(),
        scenario.get("seed").and_then(Json::as_int).unwrap_or(-1),
        if budget_spent {
            "; the budget ran out"
        } else {
            ""
        }
    ));
    Ok(lines)
}

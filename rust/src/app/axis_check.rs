//! The time axis check (ADR-0037, EXP-0041), the port of Java's `AxisCheck`: `axis-check PLAN` runs every run of a
//! plan whose scenarios are all lab scripts one tick at a time, and compares the time axis of the finished run with the
//! view the laboratory showed at the end of every tick, and the run with its replay in one jump. Then, from a set of
//! return ticks, it goes back with the laboratory's own controller as a click on the axis does, steps once along the
//! run the click kept ahead, clicks the run's end, and compares what it finds with what the run showed. One row per
//! run, printed without provenance.

use super::catalog::{self, SCRIPT_PREFIX};
use super::files;
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::experiment::{run_columns, ExperimentPlan, ResultTable};
use crate::lab::view::Status;
use crate::lab::{ClusterView, LabController, LabScript, LabSession, TimeAxis};
use std::collections::{BTreeMap, BTreeSet};

/// The measures after a run's identity columns.
pub const MEASURES: [&str; 11] = [
    "end_tick",
    "actions",
    "spans",
    "marks",
    "status_mismatches",
    "leader_mismatches",
    "side_mismatches",
    "shifted_mismatches",
    "jump_equal",
    "returns",
    "return_mismatches",
];

/// Besides every action's tick and the tick before it, the check goes back to every this many ticks.
pub const RETURN_STEP: i64 = 25;

/// What the view showed at the end of one tick: each server's status and term, the leader, and the cut side.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    statuses: Vec<Status>,
    terms: Vec<i64>,
    leader: Option<NodeId>,
    side: Vec<NodeId>,
}

/// A run executed one tick at a time: the session at its end, what its view showed at the end of every tick, and the
/// whole view at each return tick.
pub struct Stepped {
    pub session: LabSession,
    pub shown: Vec<Shown>,
    pub kept: BTreeMap<i64, ClusterView>,
}

/// Fails unless every scenario of the plan is a lab script, before anything runs.
pub fn require_scripts(plan: &ExperimentPlan) -> Result<()> {
    for name in &plan.scenarios {
        if !name.starts_with(SCRIPT_PREFIX) {
            return argument(format!("The axis check runs lab scripts only, not {name}"));
        }
    }
    Ok(())
}

/// The table of a plan's runs, in plan order: the identity cells as the experiment runner writes them, then
/// [`MEASURES`].
pub fn table(plan: &ExperimentPlan, plan_file: &str) -> Result<ResultTable> {
    require_scripts(plan)?;
    let mut scripts = BTreeMap::new();
    for name in &plan.scenarios {
        let file = files::resolve_sibling(plan_file, &name[SCRIPT_PREFIX.len()..])?;
        scripts.insert(name.clone(), files::read_script(&file)?);
    }
    table_of(plan, &scripts)
}

/// [`table`] for scripts already read, by scenario name: the evidence of `axis-check PLAN DIR` records the digests of
/// the very texts the table came from (ADR-0042).
pub fn table_of(
    plan: &ExperimentPlan,
    scripts: &BTreeMap<String, LabScript>,
) -> Result<ResultTable> {
    require_scripts(plan)?;
    let mut columns = run_columns(plan);
    columns.extend(MEASURES.iter().map(|measure| measure.to_string()));
    let mut rows = Vec::new();
    for spec in plan.runs() {
        let script = &scripts[&spec.scenario];
        let scenario = catalog::script(&spec.scenario, script.clone())?;
        let shape = spec.cluster.clone().unwrap_or(scenario.shape);
        let mut row = vec![spec.scenario.clone()];
        if let Some(cluster) = &spec.cluster {
            row.extend(cluster.cells());
        }
        row.push(spec.seed.to_string());
        row.push(spec.variation.jitter.to_string());
        row.push(spec.variation.loss.to_string());
        if let Some(drift) = spec.variation.drift {
            row.push(drift.to_string());
        }
        let on_run = catalog::on_run(&spec.scenario, script, spec.conditions()?, &shape)?;
        row.extend(check(&on_run)?.iter().map(i64::to_string));
        rows.push(row);
    }
    ResultTable::new(columns, rows)
}

/// The measures of one run of `script`, in [`MEASURES`] order.
pub fn check(script: &LabScript) -> Result<Vec<i64>> {
    measure(script, &step(script)?, &LabSession::replay(script)?)
}

/// Executes `script` one tick at a time, keeping what the view showed at the end of every tick.
pub fn step(script: &LabScript) -> Result<Stepped> {
    let end = script.end.ticks() as i64;
    let mut session = LabSession::new(script.setup.clone())?;
    let returns = return_ticks(script);
    let mut shown = Vec::new();
    let mut kept = BTreeMap::new();
    for tick in 0..=end {
        session.follow(script, SimTime::new(tick)?)?;
        let view = session.view()?;
        shown.push(shown_by(&view));
        if returns.contains(&tick) {
            kept.insert(tick, view);
        }
    }
    Ok(Stepped {
        session,
        shown,
        kept,
    })
}

/// The measures of `script`'s run executed tick by tick, given the same script replayed in one jump.
pub fn measure(script: &LabScript, stepped: &Stepped, jumped: &LabSession) -> Result<Vec<i64>> {
    let axis = TimeAxis::of_session(&stepped.session)?;
    let same = compare(&axis, &stepped.shown, 0)?;
    let late = compare(&axis, &stepped.shown, 1)?;
    let spans: usize = axis.lanes.iter().map(|lane| lane.spans.len()).sum();
    let returns = return_mismatches(
        &stepped.session,
        &stepped.kept,
        &stepped.session.script()?.format(),
        &stepped.session.view()?,
        &axis,
    )?;
    Ok(vec![
        script.end.ticks() as i64,
        script.actions.len() as i64,
        spans as i64,
        axis.marks.len() as i64,
        same[0],
        same[1],
        same[2],
        late[0],
        i64::from(same_run(jumped, &stepped.session)?),
        stepped.kept.len() as i64,
        returns,
    ])
}

/// How often the axis read `lag` ticks earlier differs from what was shown at the end of each tick from `lag` on:
/// server-ticks whose status or term differ, ticks whose leader differs, and ticks whose cut side differs.
pub fn compare(axis: &TimeAxis, shown: &[Shown], lag: i64) -> Result<[i64; 3]> {
    let (mut statuses, mut leaders, mut sides) = (0, 0, 0);
    let servers: Vec<NodeId> = axis
        .lanes
        .iter()
        .filter(|lane| lane.server)
        .map(|lane| lane.node)
        .collect();
    for tick in lag..shown.len() as i64 {
        let view = &shown[tick as usize];
        let read = tick - lag;
        for (i, &server) in servers.iter().enumerate() {
            if axis.status(server, read)? != view.statuses[i]
                || axis.term(server, read)? != view.terms[i]
            {
                statuses += 1;
            }
        }
        if axis.leader(read)? != view.leader {
            leaders += 1;
        }
        if axis.side(read)? != view.side {
            sides += 1;
        }
    }
    Ok([statuses, leaders, sides])
}

/// Whether two sessions ran the same run: the same trace and the same view now.
pub fn same_run(first: &LabSession, second: &LabSession) -> Result<bool> {
    let first_trace = first.cluster().network().trace();
    let second_trace = second.cluster().network().trace();
    let traces_equal = first_trace.len() == second_trace.len()
        && first_trace
            .iter()
            .zip(second_trace)
            .all(|(a, b)| format!("{a:?}") == format!("{b:?}"));
    Ok(traces_equal && first.view()? == second.view()?)
}

/// From each kept tick, the clicks a student makes in the window: a controller over `run`, at the run's end, goes back
/// to the tick, steps one tick along the recording it kept ahead, and clicks the run's end. Counts the return points
/// where the view gone back to differs from the one kept for that tick, or where the controller, come back, has another
/// script text than `script`, another view than `last`, or another time axis than `axis`, or still keeps a recording.
/// `run` itself is never moved.
pub fn return_mismatches(
    run: &LabSession,
    kept: &BTreeMap<i64, ClusterView>,
    script: &str,
    last: &ClusterView,
    axis: &TimeAxis,
) -> Result<i64> {
    let end = run.now().ticks() as i64;
    let mut mismatches = 0;
    for (&tick, view) in kept {
        let mut controller = LabController::over(run)?;
        controller.go_to(tick)?;
        let went_back = controller.view() == view;
        if tick < end {
            if controller.ahead_to().is_none() {
                // The click back was refused: the controller still holds the run itself, which must not move.
                mismatches += 1;
                continue;
            }
            controller.step(1)?;
            controller.go_to(end)?;
        }
        let came_back = controller.script()? == script
            && controller.view() == last
            && controller.axis()? == *axis
            && controller.ahead_to().is_none();
        if !went_back || !came_back {
            mismatches += 1;
        }
    }
    Ok(mismatches)
}

/// Every [`RETURN_STEP`]th tick, and every action's tick and the tick before it, within the run.
pub fn return_ticks(script: &LabScript) -> BTreeSet<i64> {
    let end = script.end.ticks() as i64;
    let mut ticks: BTreeSet<i64> = (0..=end).step_by(RETURN_STEP as usize).collect();
    for action in &script.actions {
        let at = action.at().ticks() as i64;
        ticks.insert(at);
        if at > 0 {
            ticks.insert(at - 1);
        }
    }
    ticks
}

fn shown_by(view: &ClusterView) -> Shown {
    Shown {
        statuses: view.nodes.iter().map(|node| node.status).collect(),
        terms: view.nodes.iter().map(|node| node.term).collect(),
        leader: view.leader,
        side: view.partition_side.clone(),
    }
}

#[cfg(test)]
mod tests {
    //! Ported from Java's `AxisCheckTest`.
    use super::*;
    use crate::lab::LabAction;

    const LAB_SESSION: [i64; 11] = [200, 7, 27, 0, 0, 0, 0, 22, 1, 20, 0];

    fn n(number: i64) -> NodeId {
        NodeId::new(number).unwrap()
    }

    fn t(ticks: i64) -> SimTime {
        SimTime::new(ticks).unwrap()
    }

    fn session_fixture() -> LabScript {
        let file = format!(
            "{}/../src/test/fixtures/lab-session.script",
            env!("CARGO_MANIFEST_DIR")
        );
        LabScript::parse(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    fn refused_at_ten(script: &LabScript) -> LabScript {
        let mut actions = vec![LabAction::Command(t(10), n(1), "zz=1".into())];
        actions.extend(script.actions.iter().cloned());
        LabScript::new(script.setup.clone(), actions, script.end).unwrap()
    }

    #[test]
    fn the_lab_session_fixture_measures_as_counted_by_hand() {
        assert_eq!(LAB_SESSION.to_vec(), check(&session_fixture()).unwrap());
    }

    #[test]
    fn return_ticks_are_every_step_and_around_each_action() {
        let ticks: Vec<i64> = return_ticks(&session_fixture()).into_iter().collect();
        assert_eq!(
            vec![
                0, 25, 39, 40, 49, 50, 54, 55, 75, 99, 100, 109, 110, 119, 120, 125, 149, 150, 175,
                200
            ],
            ticks
        );
    }

    #[test]
    fn the_comparison_counts_each_difference_it_is_shown() {
        let axis = TimeAxis::of_session(&LabSession::replay(&session_fixture()).unwrap()).unwrap();
        let servers: Vec<NodeId> = (1..=5).map(n).collect();
        let mut shown: Vec<Shown> = (0..=200)
            .map(|tick| Shown {
                statuses: servers
                    .iter()
                    .map(|&s| axis.status(s, tick).unwrap())
                    .collect(),
                terms: servers
                    .iter()
                    .map(|&s| axis.term(s, tick).unwrap())
                    .collect(),
                leader: axis.leader(tick).unwrap(),
                side: axis.side(tick).unwrap(),
            })
            .collect();
        assert_eq!([0, 0, 0], compare(&axis, &shown, 0).unwrap());
        assert_eq!([22, 5, 2], compare(&axis, &shown, 1).unwrap());
        shown[10].statuses[0] = Status::Down;
        shown[50].leader = Some(n(2));
        shown[60].side = Vec::new();
        assert_eq!([1, 1, 1], compare(&axis, &shown, 0).unwrap());
        shown[100].terms[2] = 1;
        assert_eq!(2, compare(&axis, &shown, 0).unwrap()[0]);
        shown[0].terms[1] = 1;
        assert_eq!(3, compare(&axis, &shown, 0).unwrap()[0]);
    }

    #[test]
    fn a_jump_that_leads_elsewhere_is_seen() {
        let script = session_fixture();
        let stepped = step(&script).unwrap();
        assert_eq!(201, stepped.shown.len());
        assert_eq!(
            return_ticks(&script).into_iter().collect::<Vec<_>>(),
            stepped.kept.keys().copied().collect::<Vec<_>>()
        );
        assert_eq!(t(200), stepped.session.now());
        let jumped = LabSession::replay(&script).unwrap();
        assert_eq!(
            LAB_SESSION.to_vec(),
            measure(&script, &stepped, &jumped).unwrap()
        );
        let mut otherwise = LAB_SESSION.to_vec();
        otherwise[8] = 0;
        let elsewhere = LabSession::replay(&refused_at_ten(&script)).unwrap();
        assert_eq!(otherwise, measure(&script, &stepped, &elsewhere).unwrap());
    }

    #[test]
    fn a_return_that_leads_elsewhere_is_counted() {
        let script = session_fixture();
        let run = LabSession::replay(&script).unwrap();
        let text = run.script().unwrap().format();
        let axis = TimeAxis::of_session(&run).unwrap();
        let mut kept = BTreeMap::new();
        kept.insert(25, run.rewound_to(t(25)).unwrap().view().unwrap());
        kept.insert(100, run.rewound_to(t(100)).unwrap().view().unwrap());
        kept.insert(200, run.view().unwrap());
        let view = run.view().unwrap();
        assert_eq!(
            0,
            return_mismatches(&run, &kept, &text, &view, &axis).unwrap()
        );
        assert_eq!(t(200), run.now());
        assert!(same_run(&run, &LabSession::replay(&script).unwrap()).unwrap());
        let mut actions = script.actions.clone();
        actions.push(LabAction::Command(t(200), n(3), "z=1".into()));
        let longer =
            LabSession::replay(&LabScript::new(script.setup.clone(), actions, script.end).unwrap())
                .unwrap();
        assert!(!same_run(&run, &longer).unwrap());
        let longer_text = longer.script().unwrap().format();
        let longer_view = longer.view().unwrap();
        let longer_axis = TimeAxis::of_session(&longer).unwrap();
        assert_eq!(
            3,
            return_mismatches(&run, &kept, &longer_text, &longer_view, &longer_axis).unwrap()
        );
        let other = LabSession::replay(&refused_at_ten(&script)).unwrap();
        assert_eq!(view, other.view().unwrap());
        assert!(!same_run(&run, &other).unwrap());
        let other_text = other.script().unwrap().format();
        let other_axis = TimeAxis::of_session(&other).unwrap();
        assert_eq!(
            3,
            return_mismatches(&run, &kept, &other_text, &view, &other_axis).unwrap()
        );
        assert_eq!(
            3,
            return_mismatches(&run, &kept, &other_text, &view, &axis).unwrap()
        );
        assert_eq!(
            3,
            return_mismatches(&run, &kept, &text, &longer_view, &axis).unwrap()
        );
        assert_eq!(
            3,
            return_mismatches(&run, &kept, &text, &view, &other_axis).unwrap()
        );
        kept.insert(25, run.rewound_to(t(24)).unwrap().view().unwrap());
        assert_eq!(
            1,
            return_mismatches(&run, &kept, &text, &view, &axis).unwrap()
        );
    }

    #[test]
    fn only_plans_of_scripts_are_checked() {
        let plan = ExperimentPlan::parse(
            "# chronos-experiment/1 name=x\nscenario raft\nseeds 1\nconditions jitter=0 loss=0\n",
        )
        .unwrap();
        assert!(require_scripts(&plan).is_err());
    }
}

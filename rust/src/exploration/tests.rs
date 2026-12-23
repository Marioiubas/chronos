//! Unit tests of `chronos-space/1` (ADR-0049): reading, the run order, the generated scenarios, the measures, and the
//! minimizer's search, with a stand-in for the runs.

use super::minimize::{self, Minimized};
use super::*;

const SPACE: &str = r#"{
  "schema": "chronos-space/1",
  "name": "demo",
  "base": {"model": "raft", "scenario": "raft-prevote", "conditions": {"jitter": 2, "loss": 0}, "cluster": "nodes=5"},
  "seeds": {"from": 3, "to": 4},
  "axes": [
    {"name": "loss", "path": "conditions.loss", "values": [0, 50, 150]},
    {"name": "shape", "path": "cluster", "values": ["nodes=3 timeout=20-40 heartbeat=12", "nodes=5 timeout=20-40 heartbeat=12"], "labels": ["three", "five"]}
  ],
  "target": "invariants"
}"#;

fn space() -> Space {
    Space::parse(SPACE).unwrap()
}

#[test]
fn a_space_is_read_with_its_defaults() {
    let s = space();
    assert_eq!(s.name, "demo");
    assert_eq!((s.from, s.to), (3, 4));
    assert_eq!(s.size(), 12);
    assert_eq!(s.keep, 1);
    assert_eq!(s.target, Target::Invariants);
    assert_eq!(s.axes[0].labels, ["0", "50", "150"]);
    assert_eq!(s.axes[1].labels, ["three", "five"]);
}

#[test]
fn runs_go_first_axis_outermost_and_seeds_innermost() {
    let s = space();
    let points = s.points();
    assert_eq!(points.len(), 12);
    let seen: Vec<(u64, i64, Vec<usize>)> = points
        .iter()
        .map(|p| (p.index, p.seed, p.choices.clone()))
        .collect();
    assert_eq!(seen[0], (1, 3, vec![0, 0]));
    assert_eq!(seen[1], (2, 4, vec![0, 0]));
    assert_eq!(seen[2], (3, 3, vec![0, 1]));
    assert_eq!(seen[4], (5, 3, vec![1, 0]));
    assert_eq!(seen[11], (12, 4, vec![2, 1]));
    assert_eq!(s.run_name(1), "demo-r01");
    assert_eq!(s.run_name(12), "demo-r12");
}

#[test]
fn a_runs_scenario_has_the_base_its_seed_and_its_axis_values() {
    let s = space();
    let point = &s.points()[5];
    let text = s.scenario(point).unwrap();
    let json = Json::parse(&text).unwrap();
    assert_eq!(json.get("name").and_then(Json::as_str), Some("demo-r06"));
    assert_eq!(json.get("seed").and_then(Json::as_int), Some(4));
    assert_eq!(
        json.get("conditions")
            .and_then(|c| c.get("loss"))
            .and_then(Json::as_int),
        Some(50)
    );
    assert_eq!(
        json.get("conditions")
            .and_then(|c| c.get("jitter"))
            .and_then(Json::as_int),
        Some(2)
    );
    assert_eq!(
        json.get("cluster").and_then(Json::as_str),
        Some("nodes=3 timeout=20-40 heartbeat=12")
    );
    assert!(json
        .get("description")
        .and_then(Json::as_str)
        .unwrap()
        .contains("loss=50 shape=three"));
    let target = crate::target::ALL.of_scenario(&text).unwrap();
    target.check(&text).unwrap();
}

fn refused(change: &str, from: &str, to: &str) -> String {
    let text = SPACE.replacen(from, to, 1);
    let _ = change;
    Space::parse(&text).unwrap_err().to_string()
}

#[test]
fn bad_spaces_are_refused() {
    for (what, from, to, message) in [
        ("schema", "chronos-space/1", "chronos-space/3", "schema"),
        ("seeds", "\"to\": 4", "\"to\": 2", "below"),
        (
            "base seed",
            "\"model\": \"raft\"",
            "\"seed\": 1, \"model\": \"raft\"",
            "must not hold seed",
        ),
        (
            "target",
            "\"invariants\"",
            "\"everything\"",
            "target must be",
        ),
        (
            "labels",
            "[\"three\", \"five\"]",
            "[\"three\"]",
            "labels for",
        ),
        (
            "duplicate labels",
            "[\"three\", \"five\"]",
            "[\"three\", \"three\"]",
            "two values",
        ),
        (
            "axis name",
            "\"name\": \"loss\"",
            "\"name\": \"seed\"",
            "cannot be named",
        ),
        (
            "path",
            "\"path\": \"cluster\"",
            "\"path\": \"seed\"",
            "cannot set",
        ),
        (
            "key",
            "\"target\"",
            "\"extra\": 1, \"target\"",
            "Unknown key",
        ),
        (
            "array without labels",
            "[0, 50, 150]",
            "[[0], 50, 150]",
            "give it labels",
        ),
        (
            "keep",
            "\"target\": \"invariants\"",
            "\"target\": \"invariants\", \"keep\": 101",
            "keep must be",
        ),
    ] {
        let error = refused(what, from, to);
        assert!(error.contains(message), "{what}: {error}");
    }
    let huge = SPACE.replacen("\"to\": 4", "\"to\": 9000", 1);
    assert!(Space::parse(&huge)
        .unwrap_err()
        .to_string()
        .contains("at most 10000"));
}

#[test]
fn set_path_replaces_and_creates_inside_objects_only() {
    let mut json = Json::parse(r#"{"a": {"b": 1}, "c": "x"}"#).unwrap();
    set_path(&mut json, &["a".into(), "b".into()], Json::int(2)).unwrap();
    set_path(&mut json, &["a".into(), "d".into()], Json::int(3)).unwrap();
    set_path(&mut json, &["e".into(), "f".into()], Json::int(4)).unwrap();
    assert_eq!(json.compact(), r#"{"a":{"b":2,"d":3},"c":"x","e":{"f":4}}"#);
    assert!(set_path(&mut json, &["c".into(), "g".into()], Json::int(5)).is_err());
}

fn outcome(s: &Space, index: usize, found: bool, failing: &[&str]) -> Outcome {
    let point = s.points()[index].clone();
    Outcome {
        run: s.run_name(point.index),
        labels: s.labels(&point),
        point,
        verdict: if found { "fail" } else { "pass" }.into(),
        invariant_violations: usize::from(found),
        hypothesis_violations: 0,
        found,
        failing: failing.iter().map(|f| f.to_string()).collect(),
        trace_sha256: "t".into(),
        exercised: Vec::new(),
        strikes: Default::default(),
    }
}

#[test]
fn cells_measure_how_often_and_how_soon_the_target_is_found() {
    let s = space();
    let outcomes: Vec<Outcome> = (0..12)
        .map(|i| match i {
            1 => outcome(&s, i, true, &["election-safety"]),
            4 | 5 => outcome(&s, i, true, &["election-safety", "one-vote-per-term"]),
            _ => outcome(&s, i, false, &[]),
        })
        .collect();
    let cells = cells(&outcomes);
    assert_eq!(cells.len(), 6);
    assert_eq!(cells[0].found, 1);
    assert_eq!(cells[0].first_found_seed, Some(4));
    assert_eq!(cells[0].runs_to_first_found, Some(2));
    assert_eq!(cells[2].found, 2);
    assert_eq!(cells[2].runs_to_first_found, Some(1));
    assert_eq!(cells[1].first_found_seed, None);
    let table = cells_table(&s, &cells).unwrap().to_csv();
    let lines: Vec<&str> = table.lines().collect();
    assert_eq!(
        lines[0],
        "loss,shape,runs,found,found_share,first_found_seed,runs_to_first_found,failing_checks"
    );
    assert_eq!(lines[1], "0,three,2,1,0.50,4,2,election-safety:1");
    assert_eq!(lines[2], "0,five,2,0,0.00,,,");
    assert_eq!(
        lines[3],
        "50,three,2,2,1.00,3,1,election-safety:2;one-vote-per-term:2"
    );
    let runs = runs_table(&s, &outcomes).unwrap().to_csv();
    assert!(runs.starts_with(
        "run,seed,loss,shape,verdict,invariant_violations,hypothesis_violations,found,failing_checks,trace_sha256\n"
    ));
    assert!(runs.contains("\ndemo-r02,4,0,three,fail,1,0,1,election-safety,t\n"));
}

/// A stand-in run: the target fails while there is a fault named "bad", at or after tick 10, with at least 3 tasks.
fn stand_in(json: &Json) -> std::result::Result<usize, String> {
    let faults = json.get("faults").and_then(Json::as_array).unwrap_or(&[]);
    if faults
        .iter()
        .any(|f| f.get("kind").and_then(Json::as_str) == Some("invalid"))
    {
        return Err("refused".into());
    }
    let bad = faults.iter().any(|f| {
        f.get("kind").and_then(Json::as_str) == Some("bad")
            && f.get("at").and_then(Json::as_int).unwrap_or(0) >= 10
    });
    let tasks = json
        .get("workload")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|w| {
            w.get("submit")
                .and_then(|s| s.get("tasks"))
                .and_then(Json::as_int)
        })
        .sum::<i128>();
    Ok(usize::from(bad && tasks >= 3))
}

fn minimize(
    start: Json,
    budget: usize,
    test: impl FnMut(&Json) -> std::result::Result<usize, String>,
) -> Minimized {
    let target = crate::target::ALL.of_scenario(&start.compact()).unwrap();
    minimize::minimize(target, target.reductions()[0], start, budget, test)
}

#[test]
fn the_minimizer_keeps_only_what_the_failure_needs() {
    let start = Json::parse(
        r#"{"schema":"chronos-scenario/1","name":"x","model":"computemesh-1.2.1","scenario":"s","seed":1,
            "conditions":{"jitter":2,"loss":50},
            "workload":[{"at":5,"submit":{"tasks":12}},{"at":6,"submit":{"tasks":4}}],
            "faults":[{"at":30,"kind":"crash"},{"at":90,"kind":"bad"},{"at":95,"kind":"recover"}]}"#,
    )
    .unwrap();
    let Minimized {
        scenario,
        steps,
        budget_spent,
    } = minimize(start.clone(), 500, stand_in);
    assert!(!budget_spent);
    let faults = scenario.get("faults").and_then(Json::as_array).unwrap();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].get("at").and_then(Json::as_int), Some(10));
    let workload = scenario.get("workload").and_then(Json::as_array).unwrap();
    assert_eq!(workload.len(), 1);
    assert_eq!(
        workload[0]
            .get("submit")
            .and_then(|s| s.get("tasks"))
            .and_then(Json::as_int),
        Some(3)
    );
    assert_eq!(scenario.get("horizon").and_then(Json::as_int), Some(11));
    assert_eq!(
        scenario
            .get("cluster")
            .and_then(|c| c.get("workers"))
            .and_then(Json::as_int),
        Some(1)
    );
    assert_eq!(
        scenario.get("conditions").unwrap().compact(),
        r#"{"jitter":0,"loss":0}"#
    );
    assert_eq!(stand_in(&scenario), Ok(1));
    assert!(steps.iter().all(|s| s.result != "kept" || s.violations > 0));
    // The same search gives the same steps.
    assert_eq!(minimize(start, 500, stand_in).steps, steps);
}

#[test]
fn the_budget_stops_the_search_and_invalid_candidates_are_skipped() {
    let start = Json::parse(
        r#"{"model":"computemesh-1.2.1","seed":1,"conditions":{"jitter":0,"loss":0},
            "workload":[{"at":5,"submit":{"tasks":12}}],
            "faults":[{"at":90,"kind":"bad"}]}"#,
    )
    .unwrap();
    let out = minimize(start.clone(), 3, stand_in);
    assert!(out.budget_spent);
    assert_eq!(out.steps.len(), 3);
    let refusing = |json: &Json| -> std::result::Result<usize, String> {
        if json
            .get("faults")
            .and_then(Json::as_array)
            .is_some_and(<[Json]>::is_empty)
        {
            Err("no faults".into())
        } else {
            stand_in(json)
        }
    };
    let out = minimize(start, 500, refusing);
    assert_eq!(out.steps[0].result, "invalid");
}

#[test]
fn a_raft_scenario_loses_options_its_failure_does_not_need() {
    let start = Json::parse(
        r#"{"model":"raft","seed":1,"conditions":{"jitter":2,"loss":50,"drift":40},"cluster":"nodes=5 disk=8 persist=later"}"#,
    )
    .unwrap();
    // Fails while persist=later stays and disk is at least 4.
    let test = |json: &Json| -> std::result::Result<usize, String> {
        let cluster = json.get("cluster").and_then(Json::as_str).unwrap_or("");
        let disk = cluster
            .split_whitespace()
            .find_map(|t| t.strip_prefix("disk=")?.parse::<i32>().ok())
            .unwrap_or(0);
        Ok(usize::from(cluster.contains("persist=later") && disk >= 4))
    };
    let out = minimize(start, 500, test);
    assert_eq!(
        out.scenario.get("cluster").and_then(Json::as_str),
        Some("disk=4 persist=later")
    );
    assert_eq!(
        out.scenario.get("conditions").unwrap().compact(),
        r#"{"jitter":0,"loss":0}"#
    );
}

/// `minimize passes=2` with a stand-in test.
fn by_component(
    start: &str,
    test: impl FnMut(&Json) -> std::result::Result<usize, String>,
) -> Minimized {
    let start = Json::parse(start).unwrap();
    let target = crate::target::ALL.of_scenario(&start.compact()).unwrap();
    minimize::minimize(target, target.reductions()[1], start, 500, test)
}

/// The changes that were kept, in order.
fn kept(out: &Minimized) -> Vec<&str> {
    out.steps
        .iter()
        .filter(|s| s.result == "kept")
        .map(|s| s.change.as_str())
        .collect()
}

#[test]
fn a_component_goes_at_once_and_a_pair_goes_together() {
    let start = r#"{"model":"computemesh-1.3.0","seed":1,"conditions":{"jitter":0,"loss":0},"horizon":400,
        "workload":[{"at":5,"submit":{"tasks":1}}],
        "faults":[{"at":10,"kind":"crash","node":"n2"},{"at":20,"kind":"recover","node":"n2"},
                  {"at":30,"kind":"crash","node":"n3"},{"at":40,"kind":"recover","node":"n3"},
                  {"at":50,"kind":"commit-hold"},{"at":60,"kind":"commit-release"},
                  {"at":70,"kind":"partition","side":["n1"]},{"at":90,"kind":"heal"}]}"#;
    // Only valid with matching holds; fails while the partition is there.
    let test = |json: &Json| {
        let kinds: Vec<&str> = json
            .get("faults")
            .and_then(Json::as_array)
            .unwrap()
            .iter()
            .filter_map(|f| f.get("kind").and_then(Json::as_str))
            .collect();
        let count = |kind| kinds.iter().filter(|k| **k == kind).count();
        if count("commit-hold") != count("commit-release") {
            return Err("unmatched".into());
        }
        Ok(count("partition"))
    };
    let out = by_component(start, test);
    let kept = kept(&out);
    assert_eq!(kept[0], "remove everything on the worker");
    assert_eq!(kept[1], "remove disk at 50 60 (disk)");
    assert_eq!(kept[2], "remove job 1 at 5 (client)");
    // The partition is needed, its heal is not.
    assert!(kept[3].contains("heal"), "{kept:?}");
    let faults = out.scenario.get("faults").and_then(Json::as_array).unwrap();
    assert_eq!(faults.len(), 1);
    assert_eq!(
        faults[0].get("kind").and_then(Json::as_str),
        Some("partition")
    );
}

#[test]
fn a_job_goes_with_everything_that_names_it_and_later_jobs_are_renumbered() {
    let start = r#"{"model":"computemesh-1.3.0","seed":1,"conditions":{"jitter":0,"loss":0},"horizon":400,
        "workload":[{"at":60,"cancel":2},{"at":5,"service":{"replicas":2}},{"at":70,"cancel":1},
                    {"at":9,"service":{"replicas":2}}],
        "faults":[{"at":30,"kind":"replica-exit","job":1,"slot":0},
                  {"at":40,"kind":"health-fail","job":2,"slot":1},{"at":47,"kind":"health-pass","job":2,"slot":1}]}"#;
    // Fails while some service whose replica 1 is unhealthy for 7 ticks is cancelled later, whatever its number.
    let test = |json: &Json| {
        let list = |key: &str| json.get(key).and_then(Json::as_array).unwrap();
        let int = |e: &Json, key: &str| e.get(key).and_then(Json::as_int);
        let tick = |kind: &str| {
            list("faults")
                .iter()
                .find(|f| f.get("kind").and_then(Json::as_str) == Some(kind))
                .map(|f| (int(f, "job").unwrap(), int(f, "at").unwrap()))
        };
        let (Some((job, fail)), Some((_, pass))) = (tick("health-fail"), tick("health-pass"))
        else {
            return Ok(0);
        };
        assert!(pass - fail <= 7, "a group was made longer");
        let services = list("workload")
            .iter()
            .filter(|w| w.get("service").is_some());
        let cancelled = list("workload")
            .iter()
            .any(|w| int(w, "cancel") == Some(job));
        Ok(usize::from(
            pass - fail == 7 && cancelled && job <= services.count() as i128,
        ))
    };
    let out = by_component(start, test);
    // The exit of job 1's replica went before it, as a group of its own.
    let kept = kept(&out);
    assert_eq!(kept[0], "remove exit of replica 1/0 at 30 (worker)");
    assert_eq!(kept[1], "remove job 1 at 5 70 (client)");
    let text = out.scenario.compact();
    assert!(
        text.contains(r#""cancel":1"#) && !text.contains(r#""cancel":2"#),
        "{text}"
    );
    assert_eq!(text.matches(r#""job":1"#).count(), 2, "{text}");
    assert_eq!(text.matches("replicas").count(), 1, "{text}");
}

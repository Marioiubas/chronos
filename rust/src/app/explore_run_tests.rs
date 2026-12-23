//! Tests of `explore` and `minimize` (ADR-0049) on real runs: determinism, evidence, refusals, and a minimized
//! failure that still fails.

use super::explore_run::{explore, minimize};
use crate::evidence::json::Json;
use crate::evidence::verify::verify;
use crate::provenance;
use std::fs;
use std::path::{Path, PathBuf};

const BENCHMARKS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/benchmarks");

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chronos-explore-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn s(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

/// A table without its provenance line.
fn body(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap();
    text.split_once('\n').unwrap().1.to_string()
}

const SMALL: &str = r#"{
  "schema": "chronos-space/1",
  "name": "small",
  "base": {"model": "computemesh-1.2.1", "scenario": "worker-process-crash", "conditions": {"jitter": 0, "loss": 0},
           "horizon": 600, "workload": [{"at": 5, "submit": {"tasks": 6}}], "faults": []},
  "seeds": {"from": 1, "to": 3},
  "axes": [{"name": "schedule", "path": "faults",
            "values": [[], [{"at": 30, "kind": "crash", "node": "n3"}, {"at": 50, "kind": "recover", "node": "n3"}]],
            "labels": ["none", "crash"]}],
  "target": "check:h4-no-orphans",
  "keep": 2
}"#;

#[test]
fn explore_writes_the_same_tables_twice_and_a_bundle_that_verifies() {
    let dir = scratch("same");
    let space = dir.join("small.json");
    fs::write(&space, SMALL).unwrap();
    let build = provenance::current();
    let lines = explore(&s(&space), &s(&dir.join("a")), &build).unwrap();
    assert!(
        lines
            .iter()
            .any(|l| l == "# schedule=none: found check:h4-no-orphans in 0 of 3 runs"),
        "{lines:?}"
    );
    assert!(lines.iter().any(
        |l| l == "# schedule=crash: found check:h4-no-orphans in 3 of 3 runs, first at seed 1"
    ));
    explore(&s(&space), &s(&dir.join("b")), &build).unwrap();
    for file in ["small-runs.csv", "small-cells.csv"] {
        assert_eq!(
            body(&dir.join("a").join(file)),
            body(&dir.join("b").join(file))
        );
    }
    // keep=2: the first two found runs of the crash cell, runs 4 and 5.
    for kept in ["small-r4.json", "small-r5.json"] {
        let text = fs::read_to_string(dir.join("a").join(kept)).unwrap();
        let target = crate::target::ALL.of_scenario(&text).unwrap();
        target.check(&text).unwrap();
    }
    assert!(!dir.join("a/small-r6.json").exists());
    assert!(!dir.join("a/small-r1.json").exists());
    let verdict = verify(&dir.join("a/small-explore-evidence.json"), false).unwrap();
    assert!(verdict.problems.is_empty(), "{:?}", verdict.problems);
    // A kept scenario that no longer reads as one is a problem.
    fs::write(dir.join("a/small-r4.json"), "{}").unwrap();
    let verdict = verify(&dir.join("a/small-explore-evidence.json"), false).unwrap();
    assert!(!verdict.problems.is_empty());
}

#[test]
fn a_space_with_one_invalid_run_is_refused_before_anything_runs() {
    let dir = scratch("invalid");
    let space = dir.join("bad.json");
    fs::write(
        &space,
        SMALL.replace(
            "\"node\": \"n3\"}, {\"at\": 50",
            "\"node\": \"n9\"}, {\"at\": 50",
        ),
    )
    .unwrap();
    let error = explore(&s(&space), &s(&dir.join("out")), &provenance::current())
        .unwrap_err()
        .to_string();
    assert!(error.contains("small-r4"), "{error}");
    assert!(!dir.join("out").exists());
}

#[test]
fn minimize_shrinks_a_failure_that_still_fails_and_writes_a_bundle_contract_can_take() {
    let dir = scratch("minimize");
    let build = provenance::current();
    explore(
        &s(&{
            let space = dir.join("small.json");
            fs::write(&space, SMALL).unwrap();
            space
        }),
        &s(&dir.join("x")),
        &build,
    )
    .unwrap();
    let lines = minimize(
        &s(&dir.join("x/small-r4.json")),
        &s(&dir.join("m")),
        None,
        &build,
    )
    .unwrap();
    assert!(
        lines.iter().any(|l| l == "# target: h4-no-orphans"),
        "{lines:?}"
    );
    let min = fs::read_to_string(dir.join("m/small-r4-min.json")).unwrap();
    let json = Json::parse(&min).unwrap();
    assert_eq!(json.get("seed").and_then(Json::as_int), Some(1));
    let faults = json.get("faults").and_then(Json::as_array).unwrap();
    assert_eq!(faults.len(), 1, "{min}");
    let tasks = json.get("workload").and_then(Json::as_array).unwrap()[0]
        .get("submit")
        .and_then(|s| s.get("tasks"))
        .and_then(Json::as_int)
        .unwrap();
    assert!(tasks < 6, "{min}");
    for manifest in [
        "small-r4-min-minimize-evidence.json",
        "small-r4-min-scenario-evidence.json",
    ] {
        let verdict = verify(&dir.join("m").join(manifest), false).unwrap();
        assert!(
            verdict.problems.is_empty(),
            "{manifest}: {:?}",
            verdict.problems
        );
    }
    // The same minimization gives the same steps.
    minimize(
        &s(&dir.join("x/small-r4.json")),
        &s(&dir.join("m2")),
        None,
        &build,
    )
    .unwrap();
    assert_eq!(
        body(&dir.join("m/small-r4-min-steps.csv")),
        body(&dir.join("m2/small-r4-min-steps.csv"))
    );
    assert_eq!(
        min,
        fs::read_to_string(dir.join("m2/small-r4-min.json")).unwrap()
    );
    // And the minimized failure is a regression contract at once.
    crate::app::accept_run::contract(
        &s(&dir.join("m/small-r4-min-scenario-evidence.json")),
        &s(&dir.join("k")),
        crate::acceptance::Expect::Detected,
        None,
    )
    .unwrap();
}

#[test]
fn minimize_refuses_a_scenario_whose_target_does_not_fail() {
    let dir = scratch("nothing");
    let build = provenance::current();
    let passing = format!(
        "{}/../rust/scenarios/prevote-lossy.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let error = minimize(&passing, &s(&dir.join("m")), None, &build)
        .unwrap_err()
        .to_string();
    assert!(error.contains("nothing to minimize"), "{error}");
    let crash = format!(
        "{}/scenarios/computemesh-worker-crash.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let error = minimize(&crash, &s(&dir.join("m")), Some("i1-one-holder"), &build)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no violation"), "{error}");
    assert!(!dir.join("m").exists());
}

#[test]
fn every_benchmark_space_is_read() {
    let mut names: Vec<PathBuf> = fs::read_dir(BENCHMARKS)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    names.sort();
    assert_eq!(names.len(), 5);
    for path in names {
        crate::exploration::Space::parse(&fs::read_to_string(&path).unwrap()).unwrap();
    }
}

/// The committed benchmark results (EXP-0046) are what the code gives now: every space is explored again, and the
/// file set, each table's body, and each kept scenario are compared. The provenance lines and manifests name the
/// revision the results were made at, so they are not compared.
#[test]
fn the_committed_benchmark_results_are_reproduced() {
    let dir = scratch("benchmarks");
    let build = provenance::current();
    let mut spaces: Vec<PathBuf> = fs::read_dir(BENCHMARKS)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    spaces.sort();
    for space in spaces {
        let name = space.file_stem().unwrap().to_string_lossy().to_string();
        let committed = Path::new(BENCHMARKS).join("results").join(&name);
        let fresh = dir.join(&name);
        explore(&s(&space), &s(&fresh), &build).unwrap();
        let list = |d: &Path| {
            let mut names: Vec<String> = fs::read_dir(d)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            names.sort();
            names
        };
        assert_eq!(list(&committed), list(&fresh), "{name}: the file set");
        for file in list(&committed) {
            let (a, b) = (committed.join(&file), fresh.join(&file));
            if file.ends_with(".csv") {
                assert_eq!(body(&a), body(&b), "{name}/{file}");
            } else if !file.ends_with("-evidence.json") {
                assert_eq!(
                    fs::read_to_string(&a).unwrap(),
                    fs::read_to_string(&b).unwrap(),
                    "{name}/{file}"
                );
            }
        }
        let verdict = verify(
            &committed.join(format!("{name}-explore-evidence.json")),
            false,
        )
        .unwrap();
        assert!(
            verdict.problems.is_empty(),
            "{name}: {:?}",
            verdict.problems
        );
    }
}

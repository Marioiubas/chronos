//! Tests of `predict` and `compare` (ADR-0052, D1) as commands: deterministic predictions, bundles that verify, exit
//! statuses, and refusals.

use super::differential_run::{compare, parse_runs, predict, predict_as};
use crate::evidence::verify::verify;
use crate::provenance;
use std::fs;
use std::path::{Path, PathBuf};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/differential");

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "chronos-differential-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn s(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

#[test]
fn every_d1_scenario_predicts_the_same_bytes_twice_and_its_bundle_verifies() {
    let dir = scratch("predict");
    let build = provenance::current();
    for name in [
        "cancel-running",
        "worker-kill",
        "stale-partition",
        "publish-restart",
    ] {
        let file = format!("{DIR}/{name}.json");
        predict(&file, &s(&dir.join(format!("{name}-a"))), 5, &build).unwrap();
        predict(&file, &s(&dir.join(format!("{name}-b"))), 5, &build).unwrap();
        let read = |side: &str| {
            fs::read(
                dir.join(format!("{name}-{side}"))
                    .join(format!("{name}-prediction.json")),
            )
            .unwrap()
        };
        assert_eq!(read("a"), read("b"), "{name}");
        let manifest = dir
            .join(format!("{name}-a"))
            .join(format!("{name}-predict-evidence.json"));
        let problems = verify(&manifest, false).unwrap().problems;
        assert!(problems.is_empty(), "{name}: {problems:?}");
    }
}

#[test]
fn compare_writes_a_bundle_that_verifies_and_exits_1_on_a_discrepancy() {
    let dir = scratch("compare");
    let build = provenance::current();
    predict(
        &format!("{DIR}/worker-kill.json"),
        &s(&dir.join("p")),
        20,
        &build,
    )
    .unwrap();
    let prediction = s(&dir.join("p").join("worker-kill-prediction.json"));
    let agree = format!("{DIR}/worker-kill-fixture-agree.json");
    let discrepancy = format!("{DIR}/worker-kill-fixture-discrepancy.json");

    let ok = compare(
        &prediction,
        std::slice::from_ref(&agree),
        &s(&dir.join("a")),
        &build,
    )
    .unwrap();
    assert_eq!(ok.status, 0, "{:?}", ok.lines);
    assert!(
        ok.lines
            .iter()
            .any(|l| l.contains("h4-no-orphans reproduced")),
        "{:?}",
        ok.lines
    );
    assert!(ok
        .lines
        .iter()
        .any(|l| l.contains("hand-written fixtures, not real runs")));
    let problems = verify(
        &dir.join("a").join("worker-kill-compare-evidence.json"),
        false,
    )
    .unwrap()
    .problems;
    assert!(problems.is_empty(), "{problems:?}");

    let bad = compare(
        &prediction,
        &[agree, discrepancy],
        &s(&dir.join("b")),
        &build,
    )
    .unwrap();
    assert_eq!(bad.status, 1);
    let report = fs::read_to_string(dir.join("b").join("worker-kill-differential.json")).unwrap();
    assert!(report.contains("\"discrepancies\": 4"), "{report}");
    let problems = verify(
        &dir.join("b").join("worker-kill-compare-evidence.json"),
        false,
    )
    .unwrap()
    .problems;
    assert!(problems.is_empty(), "{problems:?}");

    // E5: a `chronos-observation/2` file gives a `chronos-differential/2` report, and its bundle verifies too.
    compare(
        &prediction,
        &[format!("{DIR}/worker-kill-fixture-v2.json")],
        &s(&dir.join("v2")),
        &build,
    )
    .unwrap();
    let report = fs::read_to_string(dir.join("v2").join("worker-kill-differential.json")).unwrap();
    assert!(report.contains("\"chronos-differential/2\""), "{report}");
    let problems = verify(
        &dir.join("v2").join("worker-kill-compare-evidence.json"),
        false,
    )
    .unwrap()
    .problems;
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn predict_and_compare_refuse_what_they_cannot_use() {
    let dir = scratch("refuse");
    let build = provenance::current();
    // A Raft scenario has no real system to compare with.
    let raft = concat!(env!("CARGO_MANIFEST_DIR"), "/scenarios/prevote-lossy.json");
    let error = predict(raft, &s(&dir.join("r")), 2, &build)
        .unwrap_err()
        .to_string();
    assert!(error.contains("only a modeled system"), "{error}");
    assert!(parse_runs(Some("0")).is_err());
    assert!(parse_runs(Some("1001")).is_err());
    assert!(parse_runs(Some("x")).is_err());
    assert_eq!(parse_runs(None).unwrap(), 20);
    // An observation of another scenario.
    predict(
        &format!("{DIR}/cancel-running.json"),
        &s(&dir.join("p")),
        2,
        &build,
    )
    .unwrap();
    let error = compare(
        &s(&dir.join("p").join("cancel-running-prediction.json")),
        &[format!("{DIR}/worker-kill-fixture-agree.json")],
        &s(&dir.join("c")),
        &build,
    )
    .err()
    .unwrap()
    .to_string();
    assert!(error.contains("other than the prediction's"), "{error}");
    assert!(!dir
        .join("c")
        .join("cancel-running-compare-evidence.json")
        .exists());
}

/// The two first scenarios of the proposed ComputeMesh 1.3 campaign
/// (ADR-0053, proposed). They
/// run on the `computemesh-1.2.1` model, whose batch rules the proposal reads
/// as unchanged in 1.3.0-rc.3; these are predictions of the model, not
/// observations of ComputeMesh.
#[test]
fn proposed_rc3_campaign_scenarios_predict_what_computemesh_documents() {
    let dir = scratch("rc3-proposal");
    let build = provenance::current();
    type Case = (
        &'static str,
        &'static str,
        &'static [(&'static str, &'static str)],
    );
    let cases: [Case; 2] = [
        (
            // failure-semantics.md: "after 5 losses the task is marked Failed".
            "worker-loss-bound",
            "1:F",
            &[
                ("i6-bounded-counters", "holds"),
                ("i4-unique-leases", "holds"),
                ("h4-no-orphans", "fails"),
            ],
        ),
        (
            // failure-semantics.md: "Nothing in a cancelled job is ever
            // retried or requeued, including when a worker running one of its
            // tasks is lost."
            "cancel-then-worker-kill",
            "1:CCCCCC",
            &[
                ("i7-no-requeue-after-cancel", "holds"),
                ("i3-fenced-results", "holds"),
                ("i5-one-outcome", "holds"),
            ],
        ),
    ];
    for (name, outcome, properties) in cases {
        let file = format!("{DIR}/{name}.json");
        predict(&file, &s(&dir.join(format!("{name}-a"))), 20, &build).unwrap();
        predict(&file, &s(&dir.join(format!("{name}-b"))), 20, &build).unwrap();
        let read = |side: &str| {
            fs::read_to_string(
                dir.join(format!("{name}-{side}"))
                    .join(format!("{name}-prediction.json")),
            )
            .unwrap()
        };
        let prediction = read("a");
        assert_eq!(prediction, read("b"), "{name}: not deterministic");
        let compact: String = prediction.split_whitespace().collect();
        assert!(
            compact.contains(&format!("{{\"outcome\":\"{outcome}\",\"runs\":20}}")),
            "{name}: expected {outcome} in all 20 runs: {prediction}"
        );
        for (id, predicted) in properties {
            assert!(
                compact.contains(&format!(
                    "\"id\":\"{id}\",\"kind\":\"{}\",\"predicted\":\"{predicted}\"",
                    if id.starts_with('h') {
                        "hypothesis"
                    } else {
                        "invariant"
                    }
                )),
                "{name}: {id} should be {predicted}: {prediction}"
            );
        }
        let manifest = dir
            .join(format!("{name}-a"))
            .join(format!("{name}-predict-evidence.json"));
        let problems = verify(&manifest, false).unwrap().problems;
        assert!(problems.is_empty(), "{name}: {problems:?}");
    }
}

/// ADR-0054: `model=` reads an rc.3 scenario file under model revision 2 of the same source, keeping the file's
/// digest so that the real runs that realized it compare; another source or an unknown name is refused.
#[test]
fn predict_reads_a_scenario_under_another_revision_of_its_model_only_for_the_same_source() {
    let dir = scratch("model");
    let build = provenance::current();
    let file = format!("{DIR}/1.3.0-rc.3/replica-coordinator-restart.json");
    predict(&file, &s(&dir.join("m1")), 3, &build).unwrap();
    predict_as(
        &file,
        &s(&dir.join("m2")),
        3,
        Some("computemesh-1.3.0-rc.3+m2"),
        &build,
    )
    .unwrap();
    let read = |d: &str| {
        crate::evidence::Json::parse(
            &fs::read_to_string(
                dir.join(d)
                    .join("replica-coordinator-restart-prediction.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let (m1, m2) = (read("m1"), read("m2"));
    let field = |j: &crate::evidence::Json, k: &str| {
        j.get(k)
            .and_then(crate::evidence::Json::as_str)
            .unwrap()
            .to_string()
    };
    assert_eq!(field(&m2, "model"), "computemesh-1.3.0-rc.3+m2");
    assert_eq!(field(&m1, "model"), "computemesh-1.3.0-rc.3");
    for k in ["system_revision", "model_source"] {
        assert_eq!(field(&m1, k), field(&m2, k), "{k}");
    }
    let scenario = |j: &crate::evidence::Json| j.get("scenario").unwrap().compact();
    assert_eq!(scenario(&m1), scenario(&m2), "the same file and SHA-256");
    let manifest = dir
        .join("m2")
        .join("replica-coordinator-restart-predict-evidence.json");
    let problems = verify(&manifest, false).unwrap().problems;
    assert!(problems.is_empty(), "{problems:?}");
    for (name, why) in [
        ("computemesh-1.2.1", "a different revision"),
        ("computemesh-1.3.0-rc.4", "no ComputeMesh model"),
    ] {
        let e = predict_as(&file, &s(&dir.join(name)), 1, Some(name), &build)
            .unwrap_err()
            .to_string();
        assert!(e.contains(why), "{name}: {e}");
    }
}

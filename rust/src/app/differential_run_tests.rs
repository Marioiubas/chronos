//! Tests of `predict` and `compare` (ADR-0052, D1) as commands: deterministic predictions, bundles that verify, exit
//! statuses, and refusals.

use super::differential_run::{compare, parse_runs, predict};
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
/// (ADR-0053). They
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

/// The batch scenarios of the ComputeMesh differential campaigns (ADR-0052, ADR-0053).
const BATCH_SCENARIOS: [&str; 7] = [
    "cancel-running",
    "cancel-then-worker-kill",
    "publish-restart",
    "stale-partition",
    "worker-kill",
    "worker-loss-bound",
    "worker-stop",
];

/// ADR-0053 E1: every batch scenario predicts the same under `computemesh-1.3.0-rc.3` as under `computemesh-1.2.1`.
/// The two predictions differ only in the pin (model name, source, revision) and in the scenario file's hash, which
/// covers the `model` line; outcomes, properties and measurements are byte for byte the same.
#[test]
fn the_rc3_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    use crate::computemesh::{V1_2_1, V1_3_0_RC3};
    let dir = scratch("rc3-pin");
    let build = provenance::current();
    let revision = |pin: crate::computemesh::Pin| {
        pin.source
            .split_once('@')
            .unwrap()
            .1
            .split_once(' ')
            .unwrap()
            .0
    };
    for name in BATCH_SCENARIOS {
        let text = fs::read_to_string(format!("{DIR}/{name}.json")).unwrap();
        let old_model = format!("\"model\": \"{}\"", V1_2_1.name);
        assert!(text.contains(&old_model), "{name} names another model");
        let rc3_dir = dir.join("rc3-scenarios");
        fs::create_dir_all(&rc3_dir).unwrap();
        let rc3_file = rc3_dir.join(format!("{name}.json"));
        fs::write(
            &rc3_file,
            text.replace(&old_model, &format!("\"model\": \"{}\"", V1_3_0_RC3.name)),
        )
        .unwrap();
        predict(
            &format!("{DIR}/{name}.json"),
            &s(&dir.join("old")),
            20,
            &build,
        )
        .unwrap();
        predict(&s(&rc3_file), &s(&dir.join("rc3")), 20, &build).unwrap();
        let read = |side: &str| {
            fs::read_to_string(dir.join(side).join(format!("{name}-prediction.json"))).unwrap()
        };
        let (old, rc3) = (read("old"), read("rc3"));
        assert!(rc3.contains(&format!("\"model\": \"{}\"", V1_3_0_RC3.name)));
        assert!(rc3.contains(&format!("\"model_source\": \"{}\"", V1_3_0_RC3.source)));
        assert!(rc3.contains(&format!(
            "\"system_revision\": \"{}\"",
            revision(V1_3_0_RC3)
        )));
        let sha = |p: &str| {
            let at = p.find("\"sha256\": \"").unwrap() + 11;
            p[at..at + 64].to_string()
        };
        let normalized = rc3
            .replace(V1_3_0_RC3.source, V1_2_1.source)
            .replace(revision(V1_3_0_RC3), revision(V1_2_1))
            .replace(V1_3_0_RC3.name, V1_2_1.name)
            .replace(&sha(&rc3), &sha(&old));
        assert_eq!(normalized, old, "{name}: the rc.3 pin predicts differently");
    }
}

/// ADR-0052 §2 under the new pin: an rc.3 prediction refuses an observation of v1.2.1.
#[test]
fn an_rc3_prediction_refuses_a_1_2_1_observation() {
    let dir = scratch("rc3-refuses");
    let build = provenance::current();
    let text = fs::read_to_string(format!("{DIR}/worker-kill.json")).unwrap();
    fs::create_dir_all(dir.join("s")).unwrap();
    let file = dir.join("s").join("worker-kill.json");
    fs::write(
        &file,
        text.replace("computemesh-1.2.1", crate::computemesh::V1_3_0_RC3.name),
    )
    .unwrap();
    predict(&s(&file), &s(&dir.join("p")), 2, &build).unwrap();
    let error = compare(
        &s(&dir.join("p").join("worker-kill-prediction.json")),
        &[format!("{DIR}/worker-kill-fixture-agree.json")],
        &s(&dir.join("c")),
        &build,
    )
    .err()
    .unwrap()
    .to_string();
    assert!(
        error.contains("a different revision needs its own model"),
        "{error}"
    );
    assert!(!dir
        .join("c")
        .join("worker-kill-compare-evidence.json")
        .exists());
}

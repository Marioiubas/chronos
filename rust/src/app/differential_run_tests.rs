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

/// Predicts every batch scenario under `pin` and under `computemesh-1.2.1`, and asserts the two predictions differ only
/// in the pin (model name, source, revision) and in the scenario file's hash, which covers the `model` line. When
/// `committed` names a directory, the pin's scenario files are read from there and must be the 1.2.1 files with only
/// the model changed; otherwise they are written to scratch.
/// ADR-0053 E3: what the 1.3 pins predict of `cmesh wait`'s exit code for each batch scenario (0 `succeeded`,
/// 2 `failed` or `cancelled`), from the outcome 1.2.1 already predicts.
/// A scenario, its predicted `exit-code`, and the `wait_exit_code` range.
type ExitCode = (&'static str, &'static str, Option<(i128, i128)>);
const EXIT_CODES: [ExitCode; 7] = [
    ("cancel-running", "holds", Some((2, 2))),
    ("cancel-then-worker-kill", "holds", Some((2, 2))),
    ("publish-restart", "holds", Some((0, 0))),
    ("stale-partition", "holds", Some((0, 0))),
    ("worker-kill", "holds", Some((0, 0))),
    ("worker-loss-bound", "holds", Some((2, 2))),
    ("worker-stop", "holds", Some((0, 0))),
];

fn assert_pin_predicts_as_1_2_1(
    pin: crate::computemesh::Pin,
    committed: Option<&str>,
    label: &str,
) {
    use crate::computemesh::V1_2_1;
    let dir = scratch(label);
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
        let swapped = text.replace(&old_model, &format!("\"model\": \"{}\"", pin.name));
        let pin_file = match committed {
            Some(sub) => {
                let file = Path::new(DIR).join(sub).join(format!("{name}.json"));
                assert_eq!(
                    fs::read_to_string(&file).unwrap(),
                    swapped,
                    "{name}: the committed {} file is not the 1.2.1 file with its model changed",
                    pin.name
                );
                file
            }
            None => {
                let pin_dir = dir.join("pin-scenarios");
                fs::create_dir_all(&pin_dir).unwrap();
                let file = pin_dir.join(format!("{name}.json"));
                fs::write(&file, swapped).unwrap();
                file
            }
        };
        predict(
            &format!("{DIR}/{name}.json"),
            &s(&dir.join("old")),
            20,
            &build,
        )
        .unwrap();
        predict(&s(&pin_file), &s(&dir.join("pin")), 20, &build).unwrap();
        let read = |side: &str| {
            fs::read_to_string(dir.join(side).join(format!("{name}-prediction.json"))).unwrap()
        };
        let (old, new) = (read("old"), read("pin"));
        // ADR-0053 E3: the 1.3 pins add the `exit-code` property and the `wait_exit_code` measurement, derived from
        // the outcome. They are checked here, then set aside: everything else must be as 1.2.1 predicts.
        let mut parsed = crate::differential::Prediction::parse(&new).unwrap();
        let exit = parsed
            .property(crate::differential::EXIT_CODE)
            .unwrap_or_else(|| panic!("{name}: no exit-code property"))
            .clone();
        let code = parsed
            .measurements
            .iter()
            .find(|m| m.0 == crate::differential::WAIT_EXIT_CODE)
            .map(|m| (m.1, m.2));
        let expected = EXIT_CODES
            .iter()
            .find(|(n, ..)| *n == name)
            .map(|(_, p, c)| (*p, *c))
            .unwrap();
        assert_eq!((exit.predicted(), code), expected, "{name}: exit-code");
        parsed
            .properties
            .retain(|p| p.id != crate::differential::EXIT_CODE);
        parsed
            .measurements
            .retain(|m| m.0 != crate::differential::WAIT_EXIT_CODE);
        let new = parsed.to_json().pretty() + "\n";
        assert!(new.contains(&format!("\"model\": \"{}\"", pin.name)));
        assert!(new.contains(&format!("\"model_source\": \"{}\"", pin.source)));
        assert!(new.contains(&format!("\"system_revision\": \"{}\"", revision(pin))));
        let sha = |p: &str| {
            let at = p.find("\"sha256\": \"").unwrap() + 11;
            p[at..at + 64].to_string()
        };
        let normalized = new
            .replace(pin.source, V1_2_1.source)
            .replace(revision(pin), revision(V1_2_1))
            .replace(pin.name, V1_2_1.name)
            .replace(&sha(&new), &sha(&old));
        assert_eq!(normalized, old, "{name}: {} predicts differently", pin.name);
    }
}

/// ADR-0053 E1: every batch scenario predicts the same under `computemesh-1.3.0-rc.3` as under `computemesh-1.2.1`.
#[test]
fn the_rc3_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(crate::computemesh::V1_3_0_RC3, None, "rc3-pin");
}

/// ADR-0054: likewise under `computemesh-1.3.0-rc.4`, from the committed files in `differential/rc4/`.
#[test]
fn the_rc4_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(crate::computemesh::V1_3_0_RC4, Some("rc4"), "rc4-pin");
}

/// ADR-0055: likewise under `computemesh-1.3.0-rc.5`, from the committed files in `differential/rc5/`. The CM13-04
/// fix touches service dispatch only, so every batch prediction is still 1.2.1's.
#[test]
fn the_rc5_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(crate::computemesh::V1_3_0_RC5, Some("rc5"), "rc5-pin");
}

/// ADR-0056: likewise under `computemesh-1.3.0-rc.6`, from `differential/rc6/`. CM13-05's fix touches service
/// replicas only.
#[test]
fn the_rc6_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(crate::computemesh::V1_3_0_RC6, Some("rc6"), "rc6-pin");
}

/// ADR-0057: likewise under `computemesh-1.3.0-rc.7`, from `differential/rc7/`. CM13-06's fix touches service
/// replicas only.
#[test]
fn the_rc7_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(crate::computemesh::V1_3_0_RC7, Some("rc7"), "rc7-pin");
}

/// ADR-0062: likewise under `computemesh-1.3.0-rc.9`, from `differential/rc9/`. rc.9 has rc.7's code.
#[test]
fn the_rc9_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(crate::computemesh::V1_3_0_RC9, Some("rc9"), "rc9-pin");
}

/// ADR-0062: `differential/rc9/` is `differential/rc7/` with only the model changed, plus the three scenarios of a
/// service stopped in and out of the gap rc.9 documents.
#[test]
fn every_rc9_scenario_is_its_rc7_file_with_the_model_changed_plus_three() {
    use crate::computemesh::{V1_3_0_RC7, V1_3_0_RC9};
    let names = |pin_dir: &str| {
        let mut names: Vec<String> = fs::read_dir(format!("{DIR}/{pin_dir}"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let rc7 = names("rc7");
    let (kept, added): (Vec<String>, Vec<String>) =
        names("rc9").into_iter().partition(|n| rc7.contains(n));
    assert_eq!(rc7, kept);
    assert_eq!(
        added,
        [
            "service-stop-during-backoff.json",
            "service-stop-while-running.json",
            "service-two-replicas-backoff.json"
        ]
    );
    for name in rc7 {
        let old = fs::read_to_string(format!("{DIR}/rc7/{name}")).unwrap();
        let new = fs::read_to_string(format!("{DIR}/rc9/{name}")).unwrap();
        let model = |pin: crate::computemesh::Pin| format!("\"model\": \"{}\"", pin.name);
        assert!(new.contains(&model(V1_3_0_RC9)), "{name}");
        assert_eq!(
            new.replace(&model(V1_3_0_RC9), &model(V1_3_0_RC7)),
            old,
            "{name}"
        );
    }
}

/// ADR-0057: `differential/rc7/` is `differential/rc6/` with only the model changed, plus `service-start-fails`, the
/// one scenario CM13-06 adds.
#[test]
fn every_rc7_scenario_is_its_rc6_file_with_the_model_changed_plus_one() {
    use crate::computemesh::{V1_3_0_RC6, V1_3_0_RC7};
    let names = |pin_dir: &str| {
        let mut names: Vec<String> = fs::read_dir(format!("{DIR}/{pin_dir}"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let rc6 = names("rc6");
    let mut rc7 = names("rc7");
    let added = rc7
        .iter()
        .position(|n| n == "service-start-fails.json")
        .unwrap();
    rc7.remove(added);
    assert_eq!(rc6, rc7);
    for name in rc6 {
        let old = fs::read_to_string(format!("{DIR}/rc6/{name}")).unwrap();
        let new = fs::read_to_string(format!("{DIR}/rc7/{name}")).unwrap();
        let model = |pin: crate::computemesh::Pin| format!("\"model\": \"{}\"", pin.name);
        assert!(new.contains(&model(V1_3_0_RC7)), "{name}");
        assert_eq!(
            new.replace(&model(V1_3_0_RC7), &model(V1_3_0_RC6)),
            old,
            "{name}"
        );
    }
}

/// ADR-0056: `differential/rc6/` is `differential/rc5/` with only the model changed, so rc.6 is predicted on exactly
/// the scenarios rc.5 was compared on.
#[test]
fn every_rc6_scenario_is_its_rc5_file_with_the_model_changed() {
    use crate::computemesh::{V1_3_0_RC5, V1_3_0_RC6};
    let names = |pin_dir: &str| {
        let mut names: Vec<String> = fs::read_dir(format!("{DIR}/{pin_dir}"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let rc5 = names("rc5");
    assert_eq!(rc5.len(), 15);
    assert_eq!(rc5, names("rc6"));
    for name in rc5 {
        let old = fs::read_to_string(format!("{DIR}/rc5/{name}")).unwrap();
        let new = fs::read_to_string(format!("{DIR}/rc6/{name}")).unwrap();
        let model = |pin: crate::computemesh::Pin| format!("\"model\": \"{}\"", pin.name);
        assert!(new.contains(&model(V1_3_0_RC6)), "{name}");
        assert_eq!(
            new.replace(&model(V1_3_0_RC6), &model(V1_3_0_RC5)),
            old,
            "{name}"
        );
    }
}

/// Every pin stays: names and sources are distinct, and none is ever edited (ADR-0054, "preserve all previous
/// candidate models").
#[test]
fn every_computemesh_pin_is_kept_and_distinct() {
    use crate::computemesh::PINS;
    let sources: Vec<(&str, &str)> = PINS.iter().map(|p| (p.name, p.source)).collect();
    assert_eq!(
        sources,
        [
            (
                "computemesh-1.2.1",
                "computemesh@4108eea9b005a4f7e371ad1a6b31079a436375e6 (v1.2.1)"
            ),
            (
                "computemesh-1.3.0-rc.3",
                "computemesh@101532e42e9cbb011858aa4f836abb805122bd1b (1.3.0-rc.3)"
            ),
            (
                "computemesh-1.3.0-rc.4",
                "computemesh@0ed3df1a42be0f71a21c2c16446e9127dac5c575 (1.3.0-rc.4)"
            ),
            (
                "computemesh-1.3.0-rc.5",
                "computemesh@7dfe920a9c07eb8a6747f9e0a356aeb78317a27b (1.3.0-rc.5)",
            ),
            (
                "computemesh-1.3.0-rc.6",
                "computemesh@f5f01e22b87cca1e3b07bdcba2b449b331be98ba (1.3.0-rc.6)",
            ),
            (
                "computemesh-1.3.0-rc.7",
                "computemesh@aceac04239ef3ecf24b111331f604a01ceb236d6 (1.3.0-rc.7)",
            ),
            (
                "computemesh-1.3.0-rc.9",
                "computemesh@e4a7c96a4b9391d2a5e4ded294b9ef702e910cd9 (1.3.0-rc.9)",
            ),
        ]
    );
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

/// ADR-0054: an rc.4 prediction refuses an observation of another revision.
#[test]
fn an_rc4_prediction_refuses_an_observation_of_another_revision() {
    let dir = scratch("rc4-refuses");
    let build = provenance::current();
    predict(
        &format!("{DIR}/rc4/worker-kill.json"),
        &s(&dir.join("p")),
        2,
        &build,
    )
    .unwrap();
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
}

/// ADR-0054 F2: the rc.4 model's service scenarios, judged by `s3-restart-accounting`, the contract read from rc.4's
/// documentation. CM13-04 (a coordinator killed before the replica's running row commits) is predicted to break it
/// in every run; the control (killed after the commit) and the other recoveries keep it.
#[test]
fn rc4_service_scenarios_predict_the_documented_restart_contract() {
    let dir = scratch("rc4-services");
    let build = provenance::current();
    // (scenario, outcome, s3, replica_starts, service_restarts)
    let cases: [(&str, &str, &str, i64, i64); 4] = [
        (
            "service-coordinator-kill-before-commit",
            "1:R",
            "fails",
            2,
            0,
        ),
        (
            "service-coordinator-kill-after-commit",
            "1:R",
            "holds",
            2,
            1,
        ),
        ("service-replica-exit", "1:RR", "holds", 4, 2),
        ("service-worker-kill", "1:R", "holds", 2, 1),
    ];
    for (name, outcome, s3, replica_starts, service_restarts) in cases {
        let file = format!("{DIR}/rc4/{name}.json");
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
            "{name}: {prediction}"
        );
        assert!(
            compact.contains(&format!(
                "\"id\":\"s3-restart-accounting\",\"kind\":\"invariant\",\"predicted\":\"{s3}\""
            )),
            "{name}: s3 should be {s3}: {prediction}"
        );
        for (measure, value) in [
            ("replica_starts", replica_starts),
            ("service_restarts", service_restarts),
        ] {
            assert!(
                compact.contains(&format!(
                    "{{\"name\":\"{measure}\",\"min\":{value},\"max\":{value}}}"
                )),
                "{name}: {measure} should be {value}: {prediction}"
            );
        }
        let manifest = dir
            .join(format!("{name}-a"))
            .join(format!("{name}-predict-evidence.json"));
        let problems = verify(&manifest, false).unwrap().problems;
        assert!(problems.is_empty(), "{name}: {problems:?}");
    }
}

/// ADR-0055: the rc.5 model's service scenarios, judged by `s3b-restart-bound`, the owner's bound read from rc.5's
/// documentation (`starts - 1 <= restarts <= starts - 1 + k`, k from the trace). CM13-04's scenario now holds; a
/// worker lost after the commit and before the spawn is the documented overcount (k = 1); a worker lost while the
/// start record is still committing counts a restart outside the bound.
#[test]
fn rc5_service_scenarios_predict_the_owners_restart_bound() {
    assert_service_predictions("rc5", S3B, &held_service_cases(("fails", (1, 1))));
}

/// ADR-0056: the rc.5 service scenarios under the rc.6 pin (CM13-05's fix). A worker lost while the start record is
/// still committing was never sent the `Assign`, so it counts no restart and the bound holds; every other service
/// scenario predicts as under rc.5.
#[test]
fn rc6_service_scenarios_predict_the_bound_holding_after_cm13_05() {
    assert_service_predictions("rc6", S3B, &held_service_cases(("holds", (0, 0))));
}

/// ADR-0057: rc.7 predicts rc.6's service table unchanged, and on `service-start-fails` no restart for the 4 tries
/// that never started (rc.6 would count 4, outside the bound).
#[test]
fn rc7_service_scenarios_predict_rc6_and_no_restart_for_a_start_that_failed() {
    assert_service_predictions("rc7", S3B, &rc7_service_cases());
}

/// ADR-0062: rc.9 predicts rc.7's service table unchanged, judged by rc.9's own bound, and `restarts` one ahead of the
/// real restarts for each replica that waits out its backoff when the service is stopped.
#[test]
fn rc9_service_scenarios_predict_rc7_and_the_documented_gap() {
    let mut all = rc7_service_cases();
    all.extend([
        (
            "service-stop-during-backoff",
            "1:C",
            "holds",
            (3, 3),
            (3, 3),
            (0, 0),
        ),
        (
            "service-two-replicas-backoff",
            "1:CC",
            "holds",
            (6, 6),
            (6, 6),
            (0, 0),
        ),
        (
            "service-stop-while-running",
            "1:C",
            "holds",
            (3, 3),
            (2, 2),
            (0, 0),
        ),
    ]);
    assert_service_predictions("rc9", "s3c-restart-bound", &all);
}

const S3B: &str = "s3b-restart-bound";

fn rc7_service_cases() -> Vec<ServiceCase> {
    let mut all = held_service_cases(("holds", (0, 0))).to_vec();
    all.push((
        "service-start-fails",
        "1:R",
        "holds",
        (1, 1),
        (0, 0),
        (0, 0),
    ));
    all
}

type Range = (i64, i64);
/// (scenario, outcome, s3b, replica_starts, service_restarts, unstarted_dispatches), measurements as (min, max).
type ServiceCase = (
    &'static str,
    &'static str,
    &'static str,
    Range,
    Range,
    Range,
);

/// The service table of ADR-0055 §5, shared by rc.5 and rc.6; `committing` is the s3b verdict and `restarts` range of
/// `service-worker-kill-while-committing`, the one row CM13-05's fix changes.
/// In `service-commit-fails` a failed batch can take the service's own submit (no service in that run: s3b not
/// exercised, measurements 0); in the others a failed start record is retried and counts nothing.
fn held_service_cases(committing: (&'static str, Range)) -> [ServiceCase; 8] {
    [
        (
            "service-coordinator-kill-before-commit",
            "1:R",
            "holds",
            (1, 1),
            (0, 0),
            (0, 0),
        ),
        (
            "service-coordinator-kill-after-commit",
            "1:R",
            "holds",
            (2, 2),
            (1, 1),
            (0, 0),
        ),
        (
            "service-replica-exit",
            "1:RR",
            "holds",
            (4, 4),
            (2, 2),
            (0, 0),
        ),
        (
            "service-worker-kill",
            "1:R",
            "holds",
            (2, 2),
            (1, 1),
            (0, 0),
        ),
        (
            "service-worker-kill-before-start",
            "1:R",
            "holds",
            (1, 1),
            (1, 1),
            (1, 1),
        ),
        (
            "service-coordinator-kill-before-start",
            "1:R",
            "holds",
            (1, 1),
            (1, 1),
            (1, 1),
        ),
        (
            "service-worker-kill-while-committing",
            "1:R",
            committing.0,
            (1, 1),
            committing.1,
            (0, 0),
        ),
        (
            "service-commit-fails",
            "1:RR",
            "holds",
            (0, 4),
            (0, 2),
            (0, 0),
        ),
    ]
}

/// Predicts each case from `differential/{pin_dir}/` twice (20 seeds), and checks determinism, the outcome, the
/// `check` verdict (the pin's restart bound), the three measurements, and the evidence.
fn assert_service_predictions(pin_dir: &str, check: &str, cases: &[ServiceCase]) {
    let dir = scratch(&format!("{pin_dir}-services"));
    let build = provenance::current();
    for &(name, outcome, verdict, replica_starts, service_restarts, unstarted) in cases {
        let file = format!("{DIR}/{pin_dir}/{name}.json");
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
            compact.contains(&format!("{{\"outcome\":\"{outcome}\",")),
            "{name}: {prediction}"
        );
        assert!(
            compact.contains(&format!(
                "\"id\":\"{check}\",\"kind\":\"invariant\",\"predicted\":\"{verdict}\""
            )),
            "{name}: {check} should be {verdict}: {prediction}"
        );
        assert!(
            !compact.contains("s3-restart-accounting"),
            "{name}: only rc.4 is judged by its equality"
        );
        for (measure, value) in [
            ("replica_starts", replica_starts),
            ("service_restarts", service_restarts),
            ("unstarted_dispatches", unstarted),
        ] {
            let (min, max) = value;
            assert!(
                compact.contains(&format!(
                    "{{\"name\":\"{measure}\",\"min\":{min},\"max\":{max}}}"
                )),
                "{name}: {measure} should be {min}..={max}: {prediction}"
            );
        }
        let manifest = dir
            .join(format!("{name}-a"))
            .join(format!("{name}-predict-evidence.json"));
        let problems = verify(&manifest, false).unwrap().problems;
        assert!(problems.is_empty(), "{name}: {problems:?}");
    }
}

/// ADR-0054 F2: services are modeled for the rc.4 pin only.
#[test]
fn services_are_refused_under_earlier_pins() {
    let dir = scratch("services-refused");
    let build = provenance::current();
    let text = fs::read_to_string(format!("{DIR}/rc4/service-replica-exit.json")).unwrap();
    for pin in [crate::computemesh::V1_2_1, crate::computemesh::V1_3_0_RC3] {
        fs::create_dir_all(dir.join("s")).unwrap();
        let file = dir.join("s").join(format!("{}.json", pin.name));
        fs::write(
            &file,
            text.replace(crate::computemesh::V1_3_0_RC4.name, pin.name),
        )
        .unwrap();
        let error = predict(&s(&file), &s(&dir.join("p")), 2, &build)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("has no services"), "{error}");
    }
}

/// ADR-0053 E3 on hand-written fixtures, labelled as such: the rc.4 pin predicts `exit-code` and `wait_exit_code`; an
/// observation that agrees, one that contradicts them (the mutation), and a harness-only property, which is
/// `not_modelled` and never `agree`.
#[test]
fn e3_exit_code_and_not_modelled_on_fixtures() {
    let dir = scratch("e3");
    let build = provenance::current();
    let file = format!("{DIR}/rc4/cancel-running.json");
    predict(&file, &s(&dir.join("p")), 5, &build).unwrap();
    let prediction = s(&dir.join("p").join("cancel-running-prediction.json"));
    let sha = crate::digest::sha256::hex_digest(fs::read_to_string(&file).unwrap().as_bytes());
    let fixture = |name: &str, exit: &str, code: i64, harness_only: &str, extra: &str| {
        let text = format!(
            r#"{{
  "schema": "chronos-observation/1",
  "evidence_class": "fixture (hand-written, no real run)",
  "name": "{name}",
  "system": {{"name": "computemesh", "revision": "0ed3df1a42be0f71a21c2c16446e9127dac5c575"}},
  "harness": {{"name": "hand-written-fixture", "revision": "none"}},
  "scenario": {{"file": "cancel-running.json", "sha256": "{sha}"}},
  "time_mapping": "none: a hand-written fixture for ADR-0053 E3's tests; no process ran",
  "injected": ["none: the cancel is only described, never performed"],
  "harness_only": [{harness_only}],
  "runs": [
    {{
      "run": 1,
      "outcome": "1:CCCCCC",
      "properties": {{"exit-code": "{exit}"{extra}}},
      "measurements": {{"wait_exit_code": {code}}}
    }}
  ]
}}
"#
        );
        let path = dir.join(format!("{name}.json"));
        fs::write(&path, text).unwrap();
        s(&path)
    };
    let run = |obs: String, out: &str| compare(&prediction, &[obs], &s(&dir.join(out)), &build);

    let good = run(
        fixture(
            "e3-agree",
            "pass",
            2,
            "\"s7-no-check-descendants\"",
            ", \"s7-no-check-descendants\": \"pass\"",
        ),
        "c-agree",
    )
    .unwrap();
    assert_eq!(good.status, 0);
    let summary = good
        .lines
        .iter()
        .find(|l| l.contains(" verdicts over "))
        .unwrap();
    assert!(summary.contains("1 not_modelled"), "{summary}");
    let report =
        fs::read_to_string(dir.join("c-agree").join("cancel-running-differential.json")).unwrap();
    let compact: String = report.split_whitespace().collect();
    let json = crate::evidence::Json::parse(&report).unwrap();
    let verdicts = json.get("verdicts").and_then(|v| v.as_array()).unwrap();
    let verdict_of = |property: &str| {
        verdicts
            .iter()
            .find(|v| v.get("property").and_then(|p| p.as_str()) == Some(property))
            .and_then(|v| v.get("verdict"))
            .and_then(|v| v.as_str())
            .unwrap()
            .to_string()
    };
    assert_eq!(verdict_of("exit-code"), "agree");
    assert_eq!(verdict_of("wait_exit_code"), "agree");
    assert_eq!(verdict_of("s7-no-check-descendants"), "not_modelled");
    assert!(compact.contains("\"not_modelled\":1"), "{report}");

    // The mutation: the code a cancelled job's wait would not give, and the property failing.
    let bad = run(fixture("e3-mutated", "fail", 0, "", ""), "c-bad").unwrap();
    assert_eq!(bad.status, 1);
    for property in ["exit-code discrepancy", "wait_exit_code discrepancy"] {
        assert!(
            bad.lines.iter().any(|l| l.contains(property)),
            "{:?}",
            bad.lines
        );
    }
    // Without a harness-only property, the summary keeps its earlier shape.
    assert!(
        !bad.lines.iter().any(|l| l.contains("not_modelled")),
        "{:?}",
        bad.lines
    );

    // A property the model predicts cannot be declared harness-only; an undeclared unknown one is refused.
    let error = run(
        fixture("e3-clash", "pass", 2, "\"exit-code\"", ""),
        "c-clash",
    )
    .err()
    .unwrap()
    .to_string();
    assert!(error.contains("declares exit-code harness-only"), "{error}");
    let error = run(
        fixture(
            "e3-unknown",
            "pass",
            2,
            "",
            ", \"s7-no-check-descendants\": \"pass\"",
        ),
        "c-unknown",
    )
    .err()
    .unwrap()
    .to_string();
    assert!(error.contains("does not know"), "{error}");
}

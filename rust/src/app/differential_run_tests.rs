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

/// ADR-0055: a reviewed sweep file widens a prediction by moving one fault, without changing the scenario file. The
/// prediction is named `-swept`, keeps each offset's own counts, reads back equal, and its bundle verifies.
#[test]
fn a_sweep_file_moves_one_fault_and_keeps_each_offsets_counts() {
    use super::differential_run::predict_with;
    use crate::differential::{Prediction, VARIED_SWEPT};
    let dir = scratch("swept");
    let build = provenance::current();
    let file = format!("{DIR}/1.3.0-rc.3/cancel-then-worker-kill.json");
    let sweep = format!("{DIR}/1.3.0-rc.3/sweeps/cancel-then-worker-kill.json");
    let out = dir.join("swept");
    predict_with(
        &file,
        &s(&out),
        4,
        Some("computemesh-1.3.0-rc.3+m2"),
        Some(&sweep),
        &build,
    )
    .unwrap();
    let text =
        fs::read_to_string(out.join("cancel-then-worker-kill-swept-prediction.json")).unwrap();
    let prediction = Prediction::parse(&text).unwrap();
    assert_eq!(
        prediction.to_json().pretty() + "\n",
        text,
        "reads back to the same bytes"
    );
    assert_eq!(prediction.name, "cancel-then-worker-kill-swept");
    assert_eq!(prediction.runs(), 8, "4 seeds at each of 2 offsets");
    assert_eq!(
        prediction.scenario_sha256,
        "d5e4b9073f842a6de28670b983fe947429eda33d60d957a889f77407fcc849a1",
        "the scenario file the real runs realized"
    );
    assert!(text.contains(VARIED_SWEPT) && text.contains("ADR-0055"));
    let swept = prediction.swept.as_ref().unwrap();
    assert_eq!(swept.offsets, vec![0, 1]);
    let h4 = |offset: usize| {
        swept.by_offset[offset]
            .properties
            .iter()
            .find(|p| p.0 == "h4-no-orphans")
            .cloned()
            .unwrap()
    };
    assert_eq!(
        (h4(0).1, h4(0).2),
        (0, 4),
        "the kill at 61 lands before the abort"
    );
    assert_eq!((h4(1).1, h4(1).2), (4, 0), "the kill at 62 lands after it");
    assert_eq!(
        prediction.property("h4-no-orphans").unwrap().predicted(),
        "varies"
    );
    assert_eq!(
        prediction
            .property("i7-no-requeue-after-cancel")
            .unwrap()
            .predicted(),
        "holds"
    );
    let orphans = |o: usize| {
        swept.by_offset[o]
            .measurements
            .iter()
            .find(|m| m.0 == "orphaned_runs")
            .map(|m| (m.1, m.2))
            .unwrap()
    };
    assert_eq!((orphans(0), orphans(1)), ((2, 2), (0, 0)));
    let manifest = out.join("cancel-then-worker-kill-swept-predict-evidence.json");
    let problems = verify(&manifest, false).unwrap().problems;
    assert!(problems.is_empty(), "{problems:?}");

    // Without a sweep file nothing changes: the same bytes as `predict_as`.
    predict_with(&file, &s(&dir.join("plain-a")), 3, None, None, &build).unwrap();
    predict(&file, &s(&dir.join("plain-b")), 3, &build).unwrap();
    let plain = |d: &str| {
        fs::read_to_string(dir.join(d).join("cancel-then-worker-kill-prediction.json")).unwrap()
    };
    assert_eq!(plain("plain-a"), plain("plain-b"));
    assert!(
        plain("plain-a").contains("\"varied\": \"seed\"")
            && !plain("plain-a").contains("by_offset")
    );

    // A swept prediction whose offsets do not add up is refused when read.
    let at = text.find("by_offset").unwrap();
    let tampered = format!(
        "{}{}",
        &text[..at],
        text[at..].replacen("\"pass\": 4,", "\"pass\": 3,", 1)
    );
    let e = Prediction::parse(&tampered).unwrap_err().to_string();
    assert!(e.contains("do not add up"), "{e}");
}

/// ADR-0055: the sweep file is a reviewed record, so everything about it is checked.
#[test]
fn a_sweep_file_is_refused_unless_it_names_its_scenario_and_stays_within_one_tick() {
    use crate::computemesh::scenario::CmScenario;
    use crate::computemesh::sweep::SweepFile;
    use crate::evidence::Json;
    let good = fs::read_to_string(format!(
        "{DIR}/1.3.0-rc.3/sweeps/cancel-then-worker-kill.json"
    ))
    .unwrap();
    assert!(SweepFile::parse(&good).is_ok());
    for (from, to, why) in [
        ("chronos-sweep/1", "chronos-sweep/2", "schema"),
        ("\"decision\"", "\"decided\"", "Unknown key"),
        ("\"offsets\": [0, 1]", "\"offsets\": [1, -1]", "must include 0"),
        ("\"offsets\": [0, 1]", "\"offsets\": [0, 2]", "wider than 1"),
        ("\"offsets\": [0, 1]", "\"offsets\": [0, 1, 1]", "listed twice"),
        ("\"offsets\": [0, 1]", "\"offsets\": [0]", "widens nothing"),
        ("\"ADR-0055\"", "\"because\"", "ADR-NNNN"),
        ("\"reason\": \"The", "\"reason\": \"  \", \"x\": \"The", "Unknown key"),
        (
            "\"offsets\": [0, 1]}",
            "\"offsets\": [0, 1]}, {\"fault\": {\"at\": 80, \"kind\": \"recover\", \"node\": \"n3\"}, \"offsets\": [0, 1]}",
            "exactly one perturbation",
        ),
        ("cancel-then-worker-kill.json", "../cancel-then-worker-kill.json", "without a directory"),
    ] {
        assert!(good.contains(from), "{from}");
        let e = SweepFile::parse(&good.replacen(from, to, 1))
            .unwrap_err()
            .to_string();
        assert!(e.contains(why), "{why}: {e}");
    }

    let text =
        fs::read_to_string(format!("{DIR}/1.3.0-rc.3/cancel-then-worker-kill.json")).unwrap();
    let sha = crate::digest::sha256::hex_digest(text.as_bytes());
    let scenario = CmScenario::from_json(&Json::parse(&text).unwrap()).unwrap();
    let sweep = SweepFile::parse(&good).unwrap();
    let variants = sweep
        .apply(&scenario, "cancel-then-worker-kill.json", &sha)
        .unwrap();
    assert_eq!(
        variants
            .iter()
            .map(|(o, v)| (*o, v.faults[0].at()))
            .collect::<Vec<_>>(),
        vec![(0, 61), (1, 62)]
    );
    assert_eq!(
        variants[1].1.faults[1], scenario.faults[1],
        "only the named fault moves"
    );
    let refused = |s: &SweepFile, sc: &CmScenario, name: &str, digest: &str| {
        s.apply(sc, name, digest).unwrap_err().to_string()
    };
    assert!(
        refused(&sweep, &scenario, "cancel-running.json", &sha).contains("not cancel-running.json")
    );
    assert!(refused(
        &sweep,
        &scenario,
        "cancel-then-worker-kill.json",
        &"0".repeat(64)
    )
    .contains("reviewed again"));
    let other_fault = SweepFile::parse(&good.replace("\"at\": 61", "\"at\": 60")).unwrap();
    assert!(refused(
        &other_fault,
        &scenario,
        "cancel-then-worker-kill.json",
        &sha
    )
    .contains("0 times"));
    // A recovery one tick after the kill: moving the kill onto it is refused.
    let mut close = scenario.clone();
    close.faults[1] = close.faults[1].with_at(62);
    assert!(refused(&sweep, &close, "cancel-then-worker-kill.json", &sha).contains("onto or past"));
    let mut short = scenario.clone();
    short.horizon = 61;
    short.faults.truncate(1);
    assert!(
        refused(&sweep, &short, "cancel-then-worker-kill.json", &sha)
            .contains("outside 1 to the horizon")
    );
}

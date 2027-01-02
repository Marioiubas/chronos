//! Tests of `predict` and `compare` (ADR-0052, D1) as commands: deterministic predictions, bundles that verify, exit
//! statuses, and refusals.

use super::differential_run::{compare, observation_check, parse_runs, predict, predict_as};
use crate::computemesh::Version;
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

    // ADR-0074: no verdict is about a measurement that is not there, so a line is.
    let text = fs::read_to_string(&agree).unwrap();
    let less = dir.join("less.json");
    let there = "\"orphaned_runs\": 2, ";
    assert!(text.contains(there));
    fs::write(&less, text.replace(there, "")).unwrap();
    let missing = |lines: &[String], what: &str| {
        let mut lines = lines.iter().filter(|l| l.contains("no verdict says so"));
        lines.any(|l| l.contains(what))
    };
    let done = compare(&prediction, &[s(&less)], &s(&dir.join("less")), &build).unwrap();
    assert_eq!(done.status, 0);
    assert!(missing(&ok.lines, "orphaned_runs in 1"), "{:?}", ok.lines);
    assert!(
        missing(&done.lines, "orphaned_runs in 2"),
        "{:?}",
        done.lines
    );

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
        ("computemesh-1.3.0-rc.4", "a different revision"),
        ("computemesh-1.3.0-rc.8", "no ComputeMesh model"),
    ] {
        let e = predict_as(&file, &s(&dir.join(name)), 1, Some(name), &build)
            .unwrap_err()
            .to_string();
        assert!(e.contains(why), "{name}: {e}");
    }
}

/// ADR-0064: `model=` reads the services of a committed rc.9 file as rc.9+m2 does. With only the rules changed they
/// would keep rc.9's reading, and s5 would fail for want of the probes that reading never sends.
#[test]
fn predict_reads_the_services_of_an_rc9_file_as_rc9_m2_does() {
    use crate::evidence::Json;
    let dir = scratch("model-rc9");
    let file = format!("{DIR}/rc9/service-start-fails.json");
    predict_as(
        &file,
        &s(&dir),
        3,
        Some("computemesh-1.3.0-rc.9+m2"),
        &provenance::current(),
    )
    .unwrap();
    let text = fs::read_to_string(dir.join("service-start-fails-prediction.json")).unwrap();
    let json = Json::parse(&text).unwrap();
    assert_eq!(
        json.get("scenario").unwrap().get("sha256").unwrap(),
        &Json::str(crate::digest::sha256::hex_digest(&fs::read(&file).unwrap())),
        "the file the real runs realized"
    );
    let prediction = crate::differential::Prediction::parse(&text).unwrap();
    assert_eq!(prediction.model, "computemesh-1.3.0-rc.9+m2");
    for id in ["s3-endpoints-ready", "s5-health-kills", "s3c-restart-bound"] {
        let p = prediction.properties.iter().find(|p| p.id == id).unwrap();
        assert_eq!((p.pass, p.fail), (3, 0), "{id}");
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

/// ADR-0053 E3: what the pins from rc.4 on predict of `cmesh wait`'s exit code for each batch scenario (0 `succeeded`,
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

/// Predicts every batch scenario under `pin` and under `computemesh-1.2.1`, and asserts the two predictions differ only
/// in the pin (model name, source, revision) and in the scenario file's hash, which covers the `model` line. When
/// `committed` names a directory, the pin's scenario files are read from there and must be the 1.2.1 files with only
/// the model changed; otherwise they are written to scratch. A pin whose rules leave the exit code out (rc.3) predicts
/// none.
fn assert_pin_predicts_as_1_2_1(pin: Version, committed: Option<&str>, label: &str) {
    let dir = scratch(label);
    let build = provenance::current();
    let revision = |pin: Version| {
        pin.source()
            .split_once('@')
            .unwrap()
            .1
            .split_once(' ')
            .unwrap()
            .0
    };
    for name in BATCH_SCENARIOS {
        let text = fs::read_to_string(format!("{DIR}/{name}.json")).unwrap();
        let old_model = format!("\"model\": \"{}\"", Version::V1_2_1.name());
        assert!(text.contains(&old_model), "{name} names another model");
        let swapped = text.replace(&old_model, &format!("\"model\": \"{}\"", pin.name()));
        let pin_file = match committed {
            Some(sub) => {
                let file = Path::new(DIR).join(sub).join(format!("{name}.json"));
                assert_eq!(
                    fs::read_to_string(&file).unwrap(),
                    swapped,
                    "{name}: the committed {} file is not the 1.2.1 file with its model changed",
                    pin.name()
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
        // ADR-0053 E3: the pins from rc.4 on add the `exit-code` property and the `wait_exit_code` measurement, derived
        // from the outcome. They are checked here, then set aside: everything else must be as 1.2.1 predicts.
        let mut parsed = crate::differential::Prediction::parse(&new).unwrap();
        let exit = parsed
            .property(crate::differential::EXIT_CODE)
            .map(|p| p.predicted());
        let code = parsed
            .measurements
            .iter()
            .find(|m| m.0 == crate::differential::WAIT_EXIT_CODE)
            .map(|m| (m.1, m.2));
        let expected = EXIT_CODES
            .iter()
            .find(|(n, ..)| *n == name && pin.rules().exit_code)
            .map_or((None, None), |(_, p, c)| (Some(*p), *c));
        assert_eq!((exit, code), expected, "{name}: exit-code");
        parsed
            .properties
            .retain(|p| p.id != crate::differential::EXIT_CODE);
        parsed
            .measurements
            .retain(|m| m.0 != crate::differential::WAIT_EXIT_CODE);
        let new = parsed.to_json().pretty() + "\n";
        assert!(new.contains(&format!("\"model\": \"{}\"", pin.name())));
        assert!(new.contains(&format!("\"model_source\": \"{}\"", pin.source())));
        assert!(new.contains(&format!("\"system_revision\": \"{}\"", revision(pin))));
        let sha = |p: &str| {
            let at = p.find("\"sha256\": \"").unwrap() + 11;
            p[at..at + 64].to_string()
        };
        let normalized = new
            .replace(pin.source(), Version::V1_2_1.source())
            .replace(revision(pin), revision(Version::V1_2_1))
            .replace(pin.name(), Version::V1_2_1.name())
            .replace(&sha(&new), &sha(&old));
        assert_eq!(
            normalized,
            old,
            "{name}: {} predicts differently",
            pin.name()
        );
    }
}

/// ADR-0053 E1: every batch scenario predicts the same under `computemesh-1.3.0-rc.3` as under `computemesh-1.2.1`.
#[test]
fn the_rc3_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(Version::V1_3_0Rc3, None, "rc3-pin");
}

/// ADR-0060: likewise under `computemesh-1.3.0-rc.4`, from the committed files in `differential/rc4/`.
#[test]
fn the_rc4_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(Version::V1_3_0Rc4, Some("rc4"), "rc4-pin");
}

/// ADR-0061: likewise under `computemesh-1.3.0-rc.5`, from the committed files in `differential/rc5/`. The CM13-04
/// fix touches service dispatch only, so every batch prediction is still 1.2.1's.
#[test]
fn the_rc5_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(Version::V1_3_0Rc5, Some("rc5"), "rc5-pin");
}

/// ADR-0056: likewise under `computemesh-1.3.0-rc.6`, from `differential/rc6/`. CM13-05's fix touches service
/// replicas only.
#[test]
fn the_rc6_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(Version::V1_3_0Rc6, Some("rc6"), "rc6-pin");
}

/// ADR-0057: likewise under `computemesh-1.3.0-rc.7`, from `differential/rc7/`. CM13-06's fix touches service
/// replicas only.
#[test]
fn the_rc7_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(Version::V1_3_0Rc7, Some("rc7"), "rc7-pin");
}

/// ADR-0062: likewise under `computemesh-1.3.0-rc.9`, from `differential/rc9/`. rc.9 has rc.7's code.
#[test]
fn the_rc9_pin_predicts_every_batch_scenario_as_1_2_1_does() {
    assert_pin_predicts_as_1_2_1(Version::V1_3_0Rc9, Some("rc9"), "rc9-pin");
}

/// ADR-0062: `differential/rc9/` is `differential/rc7/` with only the model changed, plus the three scenarios of a
/// service stopped in and out of the gap rc.9 documents.
#[test]
fn every_rc9_scenario_is_its_rc7_file_with_the_model_changed_plus_three() {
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
        let model = |pin: Version| format!("\"model\": \"{}\"", pin.name());
        assert!(new.contains(&model(Version::V1_3_0Rc9)), "{name}");
        assert_eq!(
            new.replace(&model(Version::V1_3_0Rc9), &model(Version::V1_3_0Rc7)),
            old,
            "{name}"
        );
    }
}

/// ADR-0064 C2: `differential/rc9-m2/` is rc.3's seven service files with only the model changed, plus three. None is
/// one of rc.9's twelve, which keep their hashes and are read with `model=`.
#[test]
fn every_rc9_m2_scenario_is_its_rc3_file_with_the_model_changed_plus_three() {
    let mut added = Vec::new();
    let mut copied = 0;
    for entry in fs::read_dir(format!("{DIR}/rc9-m2")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let new = fs::read_to_string(format!("{DIR}/rc9-m2/{name}")).unwrap();
        let model = |v: Version| format!("\"model\": \"{}\"", v.name());
        assert!(new.contains(&model(Version::V1_3_0Rc9M2)), "{name}");
        assert!(!Path::new(&format!("{DIR}/rc9/{name}")).exists(), "{name}");
        let Ok(old) = fs::read_to_string(format!("{DIR}/1.3.0-rc.3/{name}")) else {
            added.push(name);
            continue;
        };
        let back = new.replace(&model(Version::V1_3_0Rc9M2), &model(Version::V1_3_0Rc3));
        assert_eq!(back, old, "{name}");
        copied += 1;
    }
    added.sort();
    assert_eq!(copied, 7);
    assert_eq!(
        added,
        [
            "replica-unhealthy-commit-fails.json",
            "replica-unhealthy-coordinator-restart.json",
            "service-stop-while-held.json"
        ]
    );
}

/// ADR-0065 C3a: `differential/1.3.0/` is rc.3's seven and rc.9's twelve service files with only the model changed,
/// plus four.
#[test]
fn every_1_3_0_scenario_is_an_earlier_file_with_the_model_changed_plus_four() {
    let model = |v: Version| format!("\"model\": \"{}\"", v.name());
    let mut added = Vec::new();
    let mut copied = [0, 0];
    for entry in fs::read_dir(format!("{DIR}/1.3.0")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let new = fs::read_to_string(format!("{DIR}/1.3.0/{name}")).unwrap();
        assert!(new.contains(&model(Version::V1_3_0)), "{name}");
        let sources = [
            ("1.3.0-rc.3", Version::V1_3_0Rc3),
            ("rc9", Version::V1_3_0Rc9),
        ];
        let from = |(dir, _): &(&str, Version)| Path::new(&format!("{DIR}/{dir}/{name}")).exists();
        let Some(i) = sources.iter().position(from) else {
            added.push(name);
            continue;
        };
        let (dir, version) = sources[i];
        let old = fs::read_to_string(format!("{DIR}/{dir}/{name}")).unwrap();
        let back = new.replace(&model(Version::V1_3_0), &model(version));
        assert_eq!(back, old, "{name}");
        copied[i] += 1;
    }
    added.sort();
    assert_eq!(copied, [7, 12]);
    assert_eq!(
        added,
        [
            "replica-unhealthy-commit-held.json",
            "replica-unhealthy-coordinator-restart.json",
            "service-stop-not-saved.json",
            "service-stop-while-held.json"
        ]
    );
}

/// ADR-0065 C3a: what the four new files predict, over 20 seeds. The other nineteen predict what rc.9+m2 does
/// (`tests/v1_3_0_predictions.rs`).
#[test]
fn the_new_1_3_0_scenarios_predict_their_starts_and_restarts() {
    let one = |n: i64| (n, n);
    let none = (0, 0);
    let (up, stopped) = ("1:R", "1:C");
    assert_service_predictions(
        "1.3.0",
        "s3c-restart-bound",
        &[
            (
                "replica-unhealthy-commit-held",
                up,
                "holds",
                one(2),
                one(1),
                none,
            ),
            (
                "replica-unhealthy-coordinator-restart",
                up,
                "holds",
                one(2),
                one(1),
                none,
            ),
            (
                "service-stop-not-saved",
                stopped,
                "holds",
                one(1),
                none,
                none,
            ),
            (
                "service-stop-while-held",
                stopped,
                "holds",
                none,
                none,
                none,
            ),
        ],
    );
}

/// ADR-0064 C2: what the ten files predict, over 20 seeds.
#[test]
fn the_rc9_m2_service_scenarios_predict_their_starts_and_restarts() {
    let one = |n: i64| (n, n);
    let none = (0, 0);
    assert_service_predictions(
        "rc9-m2",
        "s3c-restart-bound",
        &[
            ("replica-crash", "1:RR", "holds", one(3), one(1), none),
            ("replica-crash-loop", "1:P", "holds", one(9), one(9), none),
            ("replica-worker-kill", "1:RR", "holds", one(3), one(1), none),
            (
                "replica-coordinator-restart",
                "1:RR",
                "holds",
                one(4),
                one(2),
                none,
            ),
            ("replica-unhealthy", "1:R", "holds", one(4), one(3), none),
            (
                "replica-stale-report",
                "1:RR",
                "holds",
                one(11),
                one(9),
                none,
            ),
            ("service-stop", "1:CC", "holds", one(2), none, none),
            ("service-stop-while-held", "1:C", "holds", none, none, none),
            (
                "replica-unhealthy-commit-fails",
                "1:R",
                "holds",
                (0, 4),
                (0, 3),
                none,
            ),
            (
                "replica-unhealthy-coordinator-restart",
                "1:R",
                "holds",
                one(2),
                one(1),
                none,
            ),
        ],
    );
}

/// ADR-0057: `differential/rc7/` is `differential/rc6/` with only the model changed, plus `service-start-fails`, the
/// one scenario CM13-06 adds.
#[test]
fn every_rc7_scenario_is_its_rc6_file_with_the_model_changed_plus_one() {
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
        let model = |pin: Version| format!("\"model\": \"{}\"", pin.name());
        assert!(new.contains(&model(Version::V1_3_0Rc7)), "{name}");
        assert_eq!(
            new.replace(&model(Version::V1_3_0Rc7), &model(Version::V1_3_0Rc6)),
            old,
            "{name}"
        );
    }
}

/// ADR-0056: `differential/rc6/` is `differential/rc5/` with only the model changed, so rc.6 is predicted on exactly
/// the scenarios rc.5 was compared on.
#[test]
fn every_rc6_scenario_is_its_rc5_file_with_the_model_changed() {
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
        let model = |pin: Version| format!("\"model\": \"{}\"", pin.name());
        assert!(new.contains(&model(Version::V1_3_0Rc6)), "{name}");
        assert_eq!(
            new.replace(&model(Version::V1_3_0Rc6), &model(Version::V1_3_0Rc5)),
            old,
            "{name}"
        );
    }
}

/// Every pin stays: names are distinct, and no name or source is ever edited (ADR-0060, "preserve all previous
/// candidate models").
#[test]
fn every_computemesh_pin_is_kept_and_distinct() {
    let sources: Vec<(&str, &str)> = Version::ALL
        .iter()
        .map(|p| (p.name(), p.source()))
        .collect();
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
                "computemesh-1.3.0-rc.3+m2",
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
            (
                "computemesh-1.3.0-rc.9+m2",
                "computemesh@e4a7c96a4b9391d2a5e4ded294b9ef702e910cd9 (1.3.0-rc.9)",
            ),
            (
                "computemesh-1.3.0",
                "computemesh@95f7339c7f9099fa372057793c5578b85b93ba39 (1.3.0)",
            ),
            (
                "computemesh-1.3.0+m2",
                "computemesh@95f7339c7f9099fa372057793c5578b85b93ba39 (1.3.0)",
            ),
            (
                "computemesh-1.3.0+m3",
                "computemesh@95f7339c7f9099fa372057793c5578b85b93ba39 (1.3.0)",
            ),
            (
                "computemesh-1.7.0",
                "computemesh@88b176efd77a075d137f4952217bd346a0bf7f95 (1.7.0)",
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
        text.replace("computemesh-1.2.1", Version::V1_3_0Rc3.name()),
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

/// ADR-0060: an rc.4 prediction refuses an observation of another revision.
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

/// ADR-0060 F2: the rc.4 model's service scenarios, judged by `s3-restart-accounting`, the contract read from rc.4's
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

/// ADR-0061: the rc.5 model's service scenarios, judged by `s3b-restart-bound`, the owner's bound read from rc.5's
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

/// The service table of ADR-0061 §5, shared by rc.5 and rc.6; `committing` is the s3b verdict and `restarts` range of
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

/// ADR-0060 F2, ADR-0063: an rc.4 service file is refused under 1.2.1, which has no services, and under rc.3, whose
/// reading takes a replica's exit as a fault and not as a workload entry.
#[test]
fn services_are_refused_under_earlier_pins() {
    let dir = scratch("services-refused");
    let build = provenance::current();
    let text = fs::read_to_string(format!("{DIR}/rc4/service-replica-exit.json")).unwrap();
    for (pin, why) in [
        (Version::V1_2_1, "has no services"),
        (Version::V1_3_0Rc3, "has no exit entry"),
    ] {
        fs::create_dir_all(dir.join("s")).unwrap();
        let file = dir.join("s").join(format!("{}.json", pin.name()));
        fs::write(&file, text.replace(Version::V1_3_0Rc4.name(), pin.name())).unwrap();
        let error = predict(&s(&file), &s(&dir.join("p")), 2, &build)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains(why), "{error}");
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

#[test]
fn observation_check_reads_what_compare_reads_and_refuses_the_rest() {
    let dir = scratch("observation-check");
    let write = |text: &str| {
        let path = dir.join("o.json");
        fs::write(&path, text).unwrap();
        s(&path)
    };
    let good = format!(
        r#"{{"schema":"chronos-observation/1","evidence_class":"fixture (hand-written, no real run)","name":"o",
            "system":{{"name":"computemesh","revision":"{}"}},"harness":{{"name":"h","revision":"r"}},
            "scenario":{{"file":"s.json","sha256":"{}"}},"time_mapping":"none","injected":[],
            "runs":[{{"run":1,"outcome":null,"properties":{{}},"measurements":{{}}}}]}}"#,
        "a".repeat(40),
        "b".repeat(64)
    );
    let lines = observation_check(&write(&good)).unwrap();
    assert!(lines[0].contains("chronos-observation/1: computemesh at aaaa"));
    assert!(lines[1].contains("fixture"));
    for (from, to, why) in [
        ("computemesh", "aegisq", "system.name must be computemesh"),
        ("observation/1", "observation/3", "schema must be"),
        ("\"run\":1", "\"run\":0", "unique number from 1"),
    ] {
        let e = observation_check(&write(&good.replace(from, to))).unwrap_err();
        assert!(e.to_string().contains(why), "{e}");
    }
    assert!(observation_check(&s(&dir.join("none.json"))).is_err());
}

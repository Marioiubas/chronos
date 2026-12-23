//! ADR-0069 L3: the committed predictions of EXP-0075 are what this build predicts, byte for byte. They were committed
//! before any campaign run of CodeProof, so a change here would move a prediction after the fact: a new model name is
//! needed instead. The evidence manifests name the build and are not compared.

use chronos::differential::Prediction;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCENARIOS: &str = "rust/differential/codeproof-1.0.0-rc.5";
const COMMITTED: &str = "docs/06-experiments/data/exp-0075/predictions";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Each scenario's name with its text and its committed prediction.
fn all() -> Vec<(String, String, String)> {
    let files = std::fs::read_dir(root().join(SCENARIOS)).unwrap();
    let mut names: Vec<String> = files
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .map(|n| n.trim_end_matches(".json").to_string())
        .collect();
    names.sort();
    assert_eq!(names.len(), 33);
    let read = |file: String| std::fs::read_to_string(root().join(file)).unwrap();
    names
        .into_iter()
        .map(|n| {
            let scenario = read(format!("{SCENARIOS}/{n}.json"));
            let prediction = read(format!("{COMMITTED}/{n}-prediction.json"));
            (n, scenario, prediction)
        })
        .collect()
}

#[test]
fn the_33_committed_predictions() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("codeproof");
    std::fs::create_dir_all(&out).unwrap();
    for (name, _, committed) in all() {
        let run = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(["predict", &format!("{SCENARIOS}/{name}.json")])
            .arg(&out)
            .arg("runs=1000")
            .current_dir(root())
            .output()
            .unwrap();
        assert!(run.status.success(), "{name}: {run:?}");
        let now = std::fs::read_to_string(out.join(format!("{name}-prediction.json"))).unwrap();
        assert!(committed == now, "{name} is not what was committed");
    }
}

/// A scenario whose pauses do not fix the order would blame the program for the test's own chance. Only the group
/// without delays leaves the order open, and says so.
#[test]
fn small_delays_change_no_result_outside_the_group_without_delays() {
    for (name, scenario, prediction) in all() {
        let p = Prediction::parse(&prediction).unwrap();
        let varies = p.properties.iter().any(|x| x.predicted() == "varies");
        let open = name.starts_with("no-delay-");
        assert_eq!(scenario.contains("No delay"), open, "{name}");
        assert!(open || (p.outcomes.len() == 1 && !varies), "{name}");
        let missed = p
            .measurements
            .iter()
            .find(|m| m.0 == "faults_not_struck")
            .unwrap();
        assert_eq!((missed.1, missed.2), (0, 0), "{name}");
    }
}

/// ADR-0069: every scenario says which of its results the trials already showed.
#[test]
fn every_scenario_says_what_was_known() {
    let mut untried = 0;
    for (name, scenario, _) in all() {
        let known = scenario.contains("\"description\": \"Known ");
        let not = scenario.contains("\"description\": \"Not tried. ");
        assert!(known != not, "{name}");
        untried += usize::from(not);
    }
    assert_eq!(untried, 20);
}

/// Every check is exercised, and every one but `l7` is predicted to fail somewhere. The model has no way to break `l7`.
#[test]
fn the_scenarios_reach_every_check() {
    let predictions: Vec<Prediction> = all()
        .iter()
        .map(|(_, _, p)| Prediction::parse(p).unwrap())
        .collect();
    for (i, first) in predictions[0].properties.iter().enumerate() {
        let predicted: Vec<&str> = predictions
            .iter()
            .map(|p| p.properties[i].predicted())
            .collect();
        assert!(predicted.contains(&"holds"), "{} never holds", first.id);
        let fails = predicted.contains(&"fails");
        assert_eq!(fails, first.id != "l7-serial-seen-by-gate", "{}", first.id);
    }
}

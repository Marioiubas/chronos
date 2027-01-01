//! ADR-0077: the committed predictions of EXP-0120 are what this build predicts, byte for byte. They were committed
//! before any campaign run of CodeProof 1.0.0-rc.14, so a change here would move a prediction after the fact: a new model
//! name is needed instead.

use chronos::differential::Prediction;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCENARIOS: &str = "rust/differential/codeproof-1.0.0-rc.14";
const COMMITTED: &str = "docs/06-experiments/data/exp-0120/predictions";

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
    assert_eq!(names.len(), 82);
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
fn the_82_committed_predictions() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("codeproof-repaired");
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

/// The repair is predicted to hold, half an entry is predicted to stop everybody as the documents say, and only the
/// group without delays leaves the order of the commands open.
#[test]
fn what_the_predictions_say() {
    let mut broken = Vec::new();
    for (name, scenario, prediction) in all() {
        let p = Prediction::parse(&prediction).unwrap();
        for x in &p.properties {
            match x.predicted() {
                "holds" | "not_exercised" => {}
                other => broken.push(format!("{name} {} {other}", x.id)),
            }
        }
        let open = name.starts_with("no-delay-");
        assert_eq!(scenario.contains("No delay"), open, "{name}");
        assert!(open || p.outcomes.len() == 1, "{name}");
        let (_, least, most) = p
            .measurements
            .iter()
            .find(|m| m.0 == "faults_not_struck")
            .unwrap();
        assert_eq!((*least, *most), (0, 0), "{name}");
    }
    let stopped = ["half-entry", "half-entry-gate", "half-first-entry"];
    let expected = stopped.map(|n| format!("{n} l11-dead-entry-stops-nobody fails"));
    assert_eq!(broken, expected);
}

/// Every scenario says whether its result had been seen on the real program.
#[test]
fn every_scenario_says_what_was_known() {
    let mut known = Vec::new();
    for (name, scenario, _) in all() {
        let seen =
            scenario.contains("\"description\": \"Known from trials by hand on 2027-01-01. ");
        let not = scenario.contains("\"description\": \"Not tried. ");
        assert!(seen != not, "{name}");
        known.extend(seen.then_some(name));
    }
    assert_eq!(known.len(), 6);
}

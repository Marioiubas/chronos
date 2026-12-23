//! ADR-0065 C3a: the committed predictions of EXP-0068 are what this build predicts, byte for byte. They were committed
//! before any real run of ComputeMesh 1.3.0, so a change here would move a prediction after the fact: a new model name
//! is needed instead. The evidence manifests name the build and are not compared.
//!
//! Nineteen of the 23 scenarios of `differential/1.3.0/` are earlier files under a new name, and predict
//! under it exactly what EXP-0067 predicted for them under rc.9+m2. A difference would mean that the new name's rules
//! are not rc.9+m2's.

use std::path::{Path, PathBuf};
use std::process::Command;

const COMMITTED: &str = "docs/06-experiments/data/exp-0068/predictions";
/// EXP-0067's predictions, committed before any real run.
const RC9_M2: &str = "docs/06-experiments/data/exp-0067/predictions";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Predicts every scenario of the directory, in parallel, and returns each name with its prediction.
fn predictions(out: &str, options: &[&str]) -> Vec<(String, String)> {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(out);
    std::fs::create_dir_all(&out).unwrap();
    let files = std::fs::read_dir(root().join("rust/differential/1.3.0")).unwrap();
    let mut names: Vec<String> = files
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .map(|n| n.trim_end_matches(".json").to_string())
        .collect();
    names.sort();
    assert_eq!(names.len(), 23);
    let run = |name: &String| {
        let run = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .arg("predict")
            .arg(format!("rust/differential/1.3.0/{name}.json"))
            .arg(&out)
            .arg("runs=20")
            .args(options)
            .current_dir(root())
            .output()
            .unwrap();
        assert!(run.status.success(), "{name}: {run:?}");
        let file = out.join(format!("{name}-prediction.json"));
        (name.clone(), std::fs::read_to_string(file).unwrap())
    };
    let half = names.len() / 2;
    let of = |names: &[String]| names.iter().map(run).collect::<Vec<_>>();
    std::thread::scope(|scope| {
        let second = scope.spawn(|| of(&names[half..]));
        let mut all = of(&names[..half]);
        all.extend(second.join().unwrap());
        all
    })
}

#[test]
fn the_23_committed_predictions() {
    for (name, now) in predictions("1.3.0", &[]) {
        let file = root()
            .join(COMMITTED)
            .join(format!("{name}-prediction.json"));
        let committed = std::fs::read_to_string(file).unwrap();
        assert!(committed == now, "{name} is not what was committed");
    }
}

#[test]
fn the_nineteen_copies_predict_what_rc9_m2_did() {
    let mut same = 0;
    for (name, now) in predictions("1.3.0-copies", &[]) {
        let old = root().join(RC9_M2).join(format!("{name}-prediction.json"));
        let new_schedule = [
            "replica-unhealthy-coordinator-restart",
            "service-stop-while-held",
        ];
        let Ok(old) = std::fs::read_to_string(old) else {
            continue;
        };
        if new_schedule.contains(&name.as_str()) {
            continue;
        }
        assert_eq!(comparable(&now), comparable(&old), "{name}");
        same += 1;
    }
    assert_eq!(same, 19);
}

/// ADR-0067 and ADR-0068: with i7 corrected, and with s5 too, all 23 predict what is committed. Only the model's name
/// differs.
#[test]
fn the_corrected_checks_change_no_prediction() {
    renames_only("+m2");
    renames_only("+m3");
}

fn renames_only(revision: &str) {
    let model = format!("computemesh-1.3.0{revision}");
    for (name, now) in predictions(&format!("1.3.0{revision}"), &[&format!("model={model}")]) {
        let file = root()
            .join(COMMITTED)
            .join(format!("{name}-prediction.json"));
        let committed = std::fs::read_to_string(file).unwrap();
        let renamed = now.replace(&format!("\"{model}\""), "\"computemesh-1.3.0\"");
        assert!(now != committed, "{name} names no new model");
        assert!(renamed == committed, "{name} differs in more than the name");
    }
}

/// A prediction without the lines that name the revision and the scenario file, which must differ.
fn comparable(prediction: &str) -> Vec<&str> {
    let names = [
        "\"model\"",
        "\"model_source\"",
        "\"system_revision\"",
        "\"sha256\"",
    ];
    let kept = |l: &&str| !names.iter().any(|n| l.trim_start().starts_with(n));
    prediction.lines().filter(kept).collect()
}

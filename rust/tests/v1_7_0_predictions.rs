//! ADR-0078: the committed predictions of EXP-0122 are what this build predicts, byte for byte. They were committed
//! before any real run of ComputeMesh 1.7.0, so a change here would move a prediction after the fact: a new model name
//! is needed instead. The evidence manifests name the build and are not compared.
//!
//! 23 of the 31 scenarios of `differential/1.7.0/` are those of 1.3.0 under a new name. All but one predict what
//! EXP-0068 predicted for them; the one is finding C1-1.

use std::path::{Path, PathBuf};
use std::process::Command;

const COMMITTED: &str = "docs/06-experiments/data/exp-0122/predictions";
/// EXP-0068's predictions for 1.3.0, committed before its real runs.
const BEFORE: &str = "docs/06-experiments/data/exp-0068/predictions";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Predicts every scenario of `differential/{folder}`, in parallel, and returns each name with its prediction.
fn predictions(folder: &str, count: usize) -> Vec<(String, String)> {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("1.7.0-from-{folder}"));
    std::fs::create_dir_all(&out).unwrap();
    let files = std::fs::read_dir(root().join("rust/differential").join(folder)).unwrap();
    let mut names: Vec<String> = files
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .map(|n| n.trim_end_matches(".json").to_string())
        .collect();
    names.sort();
    assert_eq!(names.len(), count);
    let run = |name: &String| {
        let run = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .arg("predict")
            .arg(format!("rust/differential/{folder}/{name}.json"))
            .arg(&out)
            .arg("runs=20")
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
fn the_31_committed_predictions() {
    for (name, now) in predictions("1.7.0", 31) {
        let file = root()
            .join(COMMITTED)
            .join(format!("{name}-prediction.json"));
        let committed = std::fs::read_to_string(file).unwrap();
        assert!(committed == now, "{name} is not what was committed");
    }
}

#[test]
fn of_the_23_old_scenarios_only_the_lost_stop_predicts_something_else() {
    let (mut same, mut other) = (0, Vec::new());
    let folder = root().join(COMMITTED);
    for entry in std::fs::read_dir(root().join(BEFORE)).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if !name.ends_with("-prediction.json") {
            continue;
        }
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        if comparable(&read(&path)) == comparable(&read(&folder.join(&name))) {
            same += 1;
        } else {
            other.push(name.trim_end_matches("-prediction.json").to_owned());
        }
    }
    other.sort();
    assert_eq!(
        (same, other),
        (22, vec!["service-stop-not-saved".to_owned()])
    );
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

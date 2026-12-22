//! ADR-0064 C2: the committed predictions of EXP-0067 are what this build predicts, byte for byte. They were committed
//! before any real run of s1 to s6, so a change here would move a prediction after the fact: a new model name is needed
//! instead. The evidence manifests name the build and are not compared.

use std::path::Path;
use std::process::Command;

const COMMITTED: &str = "docs/06-experiments/data/exp-0067/predictions";

/// Predicts every file of a scenario directory that `keep` accepts, and compares each with the committed one.
fn reproduces(directory: &str, count: usize, keep: fn(&str) -> bool) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("rc9-m2")
        .join(directory);
    std::fs::create_dir_all(&out).unwrap();
    let files = std::fs::read_dir(root.join("rust/differential").join(directory)).unwrap();
    let mut names: Vec<String> = files
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| keep(n))
        .map(|n| n.trim_end_matches(".json").to_string())
        .collect();
    names.sort();
    assert_eq!(names.len(), count);
    for name in names {
        let run = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .arg("predict")
            .arg(format!("rust/differential/{directory}/{name}.json"))
            .arg(&out)
            .args(["runs=20", "model=computemesh-1.3.0-rc.9+m2"])
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(run.status.success(), "{name}: {run:?}");
        let file = format!("{name}-prediction.json");
        let committed = std::fs::read(root.join(COMMITTED).join(&file)).unwrap();
        let now = std::fs::read(out.join(&file)).unwrap();
        assert!(committed == now, "{file} is not what was committed");
    }
}

#[test]
fn the_ten_rc9_m2_scenarios() {
    reproduces("rc9-m2", 10, |_| true);
}

#[test]
fn rc9_s_twelve_service_files_under_the_new_name() {
    reproduces("rc9", 12, |n| n.starts_with("service-"));
}

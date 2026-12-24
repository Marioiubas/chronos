//! ADR-0069 L5: the minimal counterexamples of EXP-0078. Each fails its check for every seed, and stops doing so when
//! any one of its commands or faults is left out.

use chronos::codeproof::scenario::LogScenario;
use chronos::differential::Prediction;
use chronos::evidence::Json;
use chronos::scenario::report::Check;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCENARIOS: &str = "rust/scenarios/codeproof-minimal";
const COMMITTED: &str = "docs/06-experiments/data/exp-0078/predictions";
const CASES: [(&str, &str); 7] = [
    ("min-clock-back", "l3-log-stays-valid"),
    ("min-floors-two-gates", "l7b-serial-order-in-log"),
    ("min-gate-joins-line", "l6-unlogged-gate-fails"),
    ("min-half-entry", "l4-next-writer-goes-on"),
    ("min-killed-before-newline", "l1-reported-is-logged"),
    ("min-two-takeovers", "l3-log-stays-valid"),
    ("min-two-takeovers-revoked", "l5-revoked-key-stays-out"),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(file: String) -> String {
    std::fs::read_to_string(root().join(file)).unwrap()
}

/// Whether `check` fails for each of the first `seeds` seeds.
fn fails(json: &Json, check: &str, seeds: u64) -> Vec<bool> {
    let mut scenario = LogScenario::from_json(json).unwrap();
    (1..=seeds as i64)
        .map(|seed| {
            scenario.seed = seed;
            let report = chronos::codeproof::scenario::run(&scenario).unwrap().report;
            let found = |c: &&Check| c.id == check;
            report.checks.iter().find(found).unwrap().status() == "fail"
        })
        .collect()
}

/// The scenario without the item `index` of the list `key`.
fn without(json: &Json, key: &str, index: usize) -> Json {
    let Json::Object(fields) = json else { panic!() };
    let mut fields = fields.clone();
    let list = &mut fields.iter_mut().find(|(k, _)| k == key).unwrap().1;
    let Json::Array(items) = list else { panic!() };
    items.remove(index);
    Json::Object(fields)
}

#[test]
fn nothing_can_be_left_out() {
    for (name, check) in CASES {
        let json = Json::parse(&read(format!("{SCENARIOS}/{name}.json"))).unwrap();
        assert!(fails(&json, check, 200).iter().all(|f| *f), "{name}");
        for key in ["workload", "faults"] {
            for i in 0..json.get(key).and_then(Json::as_array).unwrap().len() {
                let less = without(&json, key, i);
                let any = fails(&less, check, 200).iter().any(|f| *f);
                assert!(!any, "{name} still fails without {key}[{i}]");
            }
        }
    }
}

/// The predictions were committed before the runs they are compared with.
#[test]
fn the_committed_predictions() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("codeproof-minimal");
    std::fs::create_dir_all(&out).unwrap();
    let files = std::fs::read_dir(root().join(SCENARIOS)).unwrap();
    assert_eq!(files.count(), CASES.len());
    for (name, check) in CASES {
        let run = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(["predict", &format!("{SCENARIOS}/{name}.json")])
            .arg(&out)
            .arg("runs=1000")
            .current_dir(root())
            .output()
            .unwrap();
        assert!(run.status.success(), "{name}: {run:?}");
        let now = std::fs::read_to_string(out.join(format!("{name}-prediction.json"))).unwrap();
        let committed = read(format!("{COMMITTED}/{name}-prediction.json"));
        assert!(committed == now, "{name} is not what was committed");
        let p = Prediction::parse(&committed).unwrap();
        assert_eq!(p.outcomes.len(), 1, "{name}");
        let predicted = p.properties.iter().find(|x| x.id == check).unwrap();
        assert_eq!(predicted.predicted(), "fails", "{name}");
    }
}

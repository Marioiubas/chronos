//! Tests of `accept`, `contract`, and `contract-check` (ADR-0048) on real scenario bundles.

use super::accept_run::{accept, contract, contract_check};
use super::scenario_run::{open, run};
use crate::acceptance::{Expect, CONTRACT_FILE, POLICY_FILE, SCENARIO_FILE};
use crate::evidence::json::Json;
use crate::provenance;
use std::fs;
use std::path::{Path, PathBuf};

const AT: &str = "2026-12-20T12:00:00Z";
/// A run of EXP-0042 that loses a leadership by design: one-leadership-per-term fails once.
const POWER: &str = r#"{"schema":"chronos-scenario/1","name":"power-later-torn","model":"raft","scenario":"power-loss-election","seed":188,"conditions":{"jitter":1,"loss":0},"cluster":"nodes=5 timeout=20-40 heartbeat=8 disk=8 persist=later torn=on"}"#;
const MESH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/scenarios/computemesh-worker-crash.json"
);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chronos-accept-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn s(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

/// Runs the scenario in `text` into `dir/bundle` and returns its manifest's path.
fn bundle(dir: &Path, text: &str) -> PathBuf {
    let file = dir.join("scenario.json");
    fs::write(&file, text).unwrap();
    let out = dir.join("bundle");
    run(&open(&s(&file)).unwrap(), &s(&out), &provenance::current()).unwrap();
    let name = Json::parse(text)
        .unwrap()
        .get("name")
        .and_then(Json::as_str)
        .unwrap()
        .to_string();
    out.join(format!("{name}-scenario-evidence.json"))
}

fn json(path: &Path) -> Json {
    Json::parse(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn accept_writes_the_same_bytes_twice_and_maps_each_check() {
    let dir = scratch("same");
    let manifest = bundle(&dir, POWER);
    let lines = accept(&s(&manifest), &s(&dir.join("a")), AT).unwrap();
    assert!(
        lines[0].contains("acceptance report 1.0.0, fail"),
        "{lines:?}"
    );
    accept(&s(&manifest), &s(&dir.join("b")), AT).unwrap();
    let a = fs::read(dir.join("a/power-later-torn-acceptance.json")).unwrap();
    assert_eq!(
        a,
        fs::read(dir.join("b/power-later-torn-acceptance.json")).unwrap()
    );
    let report = json(&dir.join("a/power-later-torn-acceptance.json"));
    assert_eq!(
        report.get("schema_version").and_then(Json::as_str),
        Some("1.0.0")
    );
    assert_eq!(report.get("generated_at").and_then(Json::as_str), Some(AT));
    assert!(report.get("seal").is_none());
    let checks = report.get("checks").and_then(Json::as_array).unwrap();
    let failed: Vec<&Json> = checks
        .iter()
        .filter(|c| c.get("verdict").and_then(Json::as_str) == Some("fail"))
        .collect();
    assert_eq!(failed.len(), 1);
    let check = failed[0];
    assert_eq!(
        check.get("id").and_then(Json::as_str),
        Some("chronos.power-later-torn.one-leadership-per-term")
    );
    assert_eq!(check.get("kind").and_then(Json::as_str), Some("observed"));
    let reasons = check.get("reasons").and_then(Json::as_array).unwrap();
    assert!(
        reasons[0]
            .as_str()
            .unwrap()
            .starts_with("counterexample: t=81 n2:"),
        "{reasons:?}"
    );
    for c in checks {
        assert_ne!(c.get("kind").and_then(Json::as_str), Some("formal"));
        let status = c
            .get("attributes")
            .and_then(|a| a.get("chronos_status"))
            .and_then(Json::as_str)
            .unwrap();
        let verdict = c.get("verdict").and_then(Json::as_str).unwrap();
        let expected = match status {
            "pass" => "pass",
            "fail" => "fail",
            _ => "info",
        };
        assert_eq!(verdict, expected);
    }
}

#[test]
fn a_computemesh_bundle_reports_hypotheses_and_measurements_as_info() {
    let dir = scratch("mesh");
    let manifest = bundle(&dir, &fs::read_to_string(MESH).unwrap());
    accept(&s(&manifest), &s(&dir.join("a")), AT).unwrap();
    let report = json(&dir.join("a/computemesh-worker-crash-acceptance.json"));
    assert_eq!(report.get("verdict").and_then(Json::as_str), Some("pass"));
    assert_eq!(
        report
            .get("subject")
            .and_then(|s| s.get("name"))
            .and_then(Json::as_str),
        Some("chronos/computemesh-1.2.1-model")
    );
    let checks = report.get("checks").and_then(Json::as_array).unwrap();
    let h4 = checks
        .iter()
        .find(|c| {
            c.get("id").and_then(Json::as_str)
                == Some("chronos.computemesh-worker-crash.h4-no-orphans")
        })
        .unwrap();
    assert_eq!(h4.get("verdict").and_then(Json::as_str), Some("info"));
    assert_eq!(
        h4.get("measurements")
            .and_then(|m| m.get("violations"))
            .and_then(Json::as_int),
        Some(2)
    );
    let last = checks.last().unwrap();
    assert_eq!(
        last.get("id").and_then(Json::as_str),
        Some("chronos.computemesh-worker-crash.measurements")
    );
    assert_eq!(last.get("verdict").and_then(Json::as_str), Some("info"));
}

#[test]
fn a_tampered_bundle_or_another_commands_manifest_is_refused() {
    let dir = scratch("tamper");
    let manifest = bundle(&dir, POWER);
    let report = dir.join("bundle/power-later-torn-invariants.json");
    let text = fs::read_to_string(&report).unwrap();
    fs::write(&report, text.replacen("\"fail\"", "\"pass\"", 1)).unwrap();
    assert!(accept(&s(&manifest), &s(&dir.join("a")), AT).is_err());
    assert!(
        !dir.join("a").exists(),
        "nothing is written for a refused bundle"
    );
    assert!(accept(&s(&manifest), &s(&dir.join("a")), "noon").is_err());
}

#[test]
fn a_detected_contract_is_met_and_a_fixed_one_is_not_while_the_failure_reproduces() {
    let dir = scratch("contract");
    let manifest = bundle(&dir, POWER);
    for (expect, status, verdict) in [(Expect::Detected, 0, "pass"), (Expect::Fixed, 1, "fail")] {
        let k = dir.join(format!("k-{}", expect.word()));
        contract(&s(&manifest), &s(&k), expect, None).unwrap();
        assert_eq!(
            fs::read_to_string(k.join(SCENARIO_FILE)).unwrap(),
            POWER,
            "the scenario is saved byte for byte"
        );
        let policy = fs::read_to_string(k.join(POLICY_FILE)).unwrap();
        assert!(
            policy.contains(&format!(
                "checks = \"chronos.contract.power-later-torn.one-leadership-per-term.{}\"",
                expect.word()
            )),
            "{policy}"
        );
        assert!(!policy.contains("metric"), "{policy}");
        let out = dir.join(format!("run-{}", expect.word()));
        let checked = contract_check(&s(&k), &s(&out), AT, &provenance::current()).unwrap();
        assert_eq!(checked.status, status, "{:?}", checked.lines);
        assert!(checked
            .lines
            .iter()
            .any(|l| l == "# trace: the same as when the contract was saved"));
        let report = json(&out.join("power-later-torn-contract-acceptance.json"));
        assert_eq!(report.get("verdict").and_then(Json::as_str), Some(verdict));
        assert!(out.join("power-later-torn-acceptance.json").exists());
    }
    // An existing contract directory is not overwritten.
    assert!(contract(&s(&manifest), &s(&dir.join("k-fixed")), Expect::Fixed, None).is_err());
    // A check that passed has no counterexample to keep detecting.
    let named = Some(vec!["election-safety".to_string()]);
    assert!(contract(
        &s(&manifest),
        &s(&dir.join("k-none")),
        Expect::Detected,
        named
    )
    .is_err());
    assert!(contract(
        &s(&manifest),
        &s(&dir.join("k-x")),
        Expect::Fixed,
        Some(vec!["no-such".into()])
    )
    .is_err());
}

#[test]
fn a_changed_contract_file_is_refused_before_anything_runs() {
    let dir = scratch("changed");
    let manifest = bundle(&dir, POWER);
    let k = dir.join("k");
    contract(&s(&manifest), &s(&k), Expect::Detected, None).unwrap();
    let scenario = k.join(SCENARIO_FILE);
    fs::write(&scenario, POWER.replace("\"seed\":188", "\"seed\":189")).unwrap();
    let out = dir.join("out");
    assert!(contract_check(&s(&k), &s(&out), AT, &provenance::current()).is_err());
    assert!(!out.exists());
    fs::write(&scenario, POWER).unwrap();
    let policy = k.join(POLICY_FILE);
    let text = fs::read_to_string(&policy).unwrap();
    fs::write(
        &policy,
        text.replace(
            "on_inconclusive = \"block\"",
            "on_inconclusive = \"escalate\"",
        ),
    )
    .unwrap();
    assert!(contract_check(&s(&k), &s(&out), AT, &provenance::current()).is_err());
    fs::write(&policy, text).unwrap();
    assert!(fs::read_to_string(k.join(CONTRACT_FILE))
        .unwrap()
        .contains("chronos-contract/1"));
    assert_eq!(
        contract_check(&s(&k), &s(&out), AT, &provenance::current())
            .unwrap()
            .status,
        0
    );
}

/// ADR-0054: an `exercised` contract on s1 of the coordinator-restart scenario. Model revision 2 exercises s1 there
/// and the contract holds; revision 1 does not, so no such contract can be saved from it.
#[test]
fn an_exercised_contract_guards_a_check_that_must_keep_running() {
    let dir = scratch("exercised");
    let rc3 = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/differential/1.3.0-rc.3/replica-coordinator-restart.json"
    ))
    .unwrap();
    let m2 = rc3.replace(
        "\"computemesh-1.3.0-rc.3\"",
        "\"computemesh-1.3.0-rc.3+m2\"",
    );
    assert_ne!(rc3, m2);
    let s1 = Some(vec!["s1-replicas-stay-up".to_string()]);

    for sub in ["m1", "m2"] {
        fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let old = bundle(&dir.join("m1"), &rc3);
    let refused = contract(
        &s(&old),
        &s(&dir.join("k-m1")),
        Expect::Exercised,
        s1.clone(),
    );
    assert!(
        refused.is_err_and(|e| e.to_string().contains("0 observations")),
        "m1 leaves s1 unexercised (E6-2)"
    );
    assert!(!dir.join("k-m1").exists());

    let new = bundle(&dir.join("m2"), &m2);
    let k = dir.join("k");
    assert!(
        contract(&s(&new), &s(&k), Expect::Exercised, None).is_err(),
        "exercised needs checks="
    );
    contract(&s(&new), &s(&k), Expect::Exercised, s1).unwrap();
    let policy = fs::read_to_string(k.join(POLICY_FILE)).unwrap();
    assert!(policy.contains(
        "checks = \"chronos.contract.replica-coordinator-restart.s1-replicas-stay-up.exercised\""
    ));
    let out = dir.join("run");
    let checked = contract_check(&s(&k), &s(&out), AT, &provenance::current()).unwrap();
    assert_eq!(checked.status, 0, "{:?}", checked.lines);
    let report = json(&out.join("replica-coordinator-restart-contract-acceptance.json"));
    assert_eq!(report.get("verdict").and_then(Json::as_str), Some("pass"));
    let limitations = report.get("limitations").and_then(Json::as_array).unwrap();
    assert_eq!(
        limitations[1].as_str(),
        Some(crate::acceptance::EXERCISED_LIMITATION)
    );
}

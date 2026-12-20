//! Tests of ADR-0052's formats and verdicts: the outcome rebuilt from a trace, a prediction that reads back as written,
//! strict observation files, and every verdict `compare` can give.

use super::*;
use crate::computemesh::scenario as mesh;
use crate::evidence::Json;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/differential");

fn scenario(name: &str) -> mesh::CmScenario {
    let text = std::fs::read_to_string(format!("{DIR}/{name}.json")).unwrap();
    mesh::CmScenario::from_json(&Json::parse(&text).unwrap()).unwrap()
}

fn runs(name: &str, n: i64) -> Vec<ModelRun> {
    let base = scenario(name);
    (0..n)
        .map(|i| {
            let mut s = base.clone();
            s.seed += i;
            let run = mesh::run(&s).unwrap();
            ModelRun::of(&run.report, outcome(run.network.trace()))
        })
        .collect()
}

fn prediction(name: &str, n: i64) -> Prediction {
    Prediction::of(
        name,
        crate::computemesh::MODEL,
        crate::computemesh::MODEL_SOURCE,
        &format!("{name}.json"),
        &"a".repeat(64),
        &runs(name, n),
    )
    .unwrap()
}

#[test]
fn the_outcome_is_each_tasks_final_status_as_a_client_lists_it() {
    assert_eq!(runs("worker-kill", 1)[0].outcome, "1:SSSSSSSSSSSS");
    // Every task of a cancelled job is cancelled, the four running ones included.
    assert_eq!(runs("cancel-running", 1)[0].outcome, "1:CCCCCC");
    assert_eq!(outcome(&[]), "none");
}

#[test]
fn a_prediction_counts_every_run_and_reads_back_as_written() {
    let p = prediction("worker-kill", 5);
    assert_eq!(p.runs(), 5);
    assert_eq!(
        p.system_revision,
        "4108eea9b005a4f7e371ad1a6b31079a436375e6"
    );
    assert_eq!(p.property("h4-no-orphans").unwrap().predicted(), "fails");
    assert_eq!(
        p.property("i3-fenced-results").unwrap().predicted(),
        "holds"
    );
    assert_eq!(
        p.property("i7-no-requeue-after-cancel")
            .unwrap()
            .predicted(),
        "not_exercised"
    );
    let text = p.to_json().pretty();
    assert_eq!(Prediction::parse(&text).unwrap(), p);
    // The same runs give the same bytes.
    assert_eq!(prediction("worker-kill", 5).to_json().pretty(), text);
}

#[test]
fn a_prediction_that_does_not_add_up_is_refused() {
    let p = prediction("worker-kill", 2);
    let text = p.to_json().pretty();
    for (from, to) in [
        (
            "\"runs\": 2,\n    \"varied\"",
            "\"runs\": 3,\n    \"varied\"",
        ),
        ("\"predicted\": \"fails\"", "\"predicted\": \"holds\""),
        ("chronos-prediction/1", "chronos-prediction/2"),
        (
            "\"evidence_class\": \"simulated result\"",
            "\"evidence_class\": \"production observation\"",
        ),
        (
            "\"system_revision\": \"4108eea9",
            "\"system_revision\": \"5108eea9",
        ),
        (
            "\"name\": \"worker-kill\"",
            "\"name\": \"worker-kill\", \"extra\": 1",
        ),
    ] {
        assert!(text.contains(from), "{from}");
        let bad = text.replacen(from, to, 1);
        assert!(
            Prediction::parse(&bad).is_err(),
            "accepted after {from} -> {to}"
        );
    }
}

fn agree() -> String {
    std::fs::read_to_string(format!("{DIR}/worker-kill-fixture-agree.json")).unwrap()
}

#[test]
fn an_observation_is_read_strictly() {
    let o = Observation::parse(&agree()).unwrap();
    assert_eq!(o.evidence_class, FIXTURE_CLASS);
    assert_eq!(o.runs.len(), 2);
    assert_eq!(o.runs[1].outcome, None);
    let text = agree();
    for (from, to) in [
        ("\"run\": 2", "\"run\": 1"),
        ("\"run\": 1", "\"run\": 0"),
        ("\"fail\"\n      },", "\"failed\"\n      },"),
        ("\"orphaned_runs\": 2", "\"orphaned_runs\": -1"),
        ("\"orphaned_runs\": 2", "\"overlap_ticks\": 2"),
        (
            "fixture (hand-written, no real run)",
            "production observation",
        ),
        ("\"revision\": \"4108eea", "\"revision\": \"4108eeg"),
        ("\"name\": \"computemesh\"", "\"name\": \"codeproof\""),
        ("\"time_mapping\"", "\"time_map\""),
        ("\"outcome\": null", "\"outcome\": 3"),
        ("\"injected\": [\"none", "\"injected\": [\"\", \"none"),
    ] {
        assert!(text.contains(from), "{from}");
        let bad = text.replacen(from, to, 1);
        assert!(
            Observation::parse(&bad).is_err(),
            "accepted after {from} -> {to}"
        );
    }
    // The volatile section holds what it likes; the rest of the file decides.
    let free = text.replacen("\"note\":", "\"anything\": {\"x\": [1, 2]}, \"note\":", 1);
    assert!(Observation::parse(&free).is_ok());
}

fn property(pass: u64, fail: u64) -> PredictedProperty {
    PredictedProperty {
        id: "x".into(),
        kind: "invariant".into(),
        pass,
        fail,
        not_exercised: 20 - pass - fail,
    }
}

#[test]
fn a_status_the_model_produced_agrees_or_reproduces_and_any_other_is_a_discrepancy() {
    for (pass, fail, observed, verdict) in [
        (20, 0, "pass", "agree"),
        (20, 0, "fail", "discrepancy"),
        (0, 20, "fail", "reproduced"),
        (0, 20, "pass", "discrepancy"),
        (12, 8, "pass", "agree"),
        (12, 8, "fail", "reproduced"),
        (0, 0, "pass", "discrepancy"),
        (0, 0, "fail", "discrepancy"),
        (20, 0, "not_observable", "not_observable"),
        (0, 20, "not_exercised", "not_exercised"),
    ] {
        assert_eq!(
            property_verdict(&property(pass, fail), observed),
            verdict,
            "{pass}/{fail} observed {observed}"
        );
    }
}

fn with_sha(text: &str, sha: &str) -> String {
    let at = text.find("\"sha256\": \"").unwrap() + 11;
    format!("{}{sha}{}", &text[..at], &text[at + 64..])
}

#[test]
fn compare_gives_every_verdict_on_the_fixtures() {
    let p = prediction("worker-kill", 20);
    let sha = "a".repeat(64);
    let agree = Observation::parse(&with_sha(&agree(), &sha)).unwrap();
    let d = compare(&p, &[agree]).unwrap();
    let find = |run: u64, property: &str| {
        d.verdicts
            .iter()
            .find(|v| v.run == run && v.property == property)
            .unwrap()
            .verdict
    };
    assert_eq!(find(1, OUTCOME), "agree");
    assert_eq!(find(1, "i3-fenced-results"), "agree");
    assert_eq!(find(1, "h4-no-orphans"), "reproduced");
    assert_eq!(find(1, "i7-no-requeue-after-cancel"), "not_exercised");
    assert_eq!(find(1, "i9-durable-outcomes-survive"), "not_observable");
    assert_eq!(find(1, "orphaned_runs"), "agree");
    assert_eq!(find(2, OUTCOME), "not_observable");
    assert_eq!(d.discrepancies(), 0);
    // One verdict per property per run, plus the outcome and each measurement given.
    assert_eq!(d.verdicts.len(), 2 * (1 + p.properties.len()) + 3);

    let text =
        std::fs::read_to_string(format!("{DIR}/worker-kill-fixture-discrepancy.json")).unwrap();
    let bad = Observation::parse(&with_sha(&text, &sha)).unwrap();
    let d = compare(&p, &[bad]).unwrap();
    let wrong: Vec<&str> = d
        .verdicts
        .iter()
        .filter(|v| v.verdict == "discrepancy")
        .map(|v| v.property.as_str())
        .collect();
    assert_eq!(
        wrong,
        [
            OUTCOME,
            "i3-fenced-results",
            "h4-no-orphans",
            "orphaned_runs"
        ]
    );
}

#[test]
fn compare_refuses_what_cannot_be_compared() {
    let p = prediction("worker-kill", 3);
    let sha = "a".repeat(64);
    let good = with_sha(&agree(), &sha);
    let refused = |text: &str| {
        let o = Observation::parse(text).unwrap();
        compare(&p, &[o]).unwrap_err().to_string()
    };
    assert!(refused(&good.replacen("4108eea9b0", "62fbc19bd5", 1))
        .contains("different revision needs its own model"));
    assert!(refused(&with_sha(&good, &"b".repeat(64))).contains("other than the prediction's"));
    assert!(
        refused(&good.replacen("\"i3-fenced-results\"", "\"i99-made-up\"", 1))
            .contains("does not know")
    );
    assert!(
        refused(&good.replacen("\"tasks_run\"", "\"tasks_dreamt\"", 1)).contains("does not know")
    );
    let o = Observation::parse(&good).unwrap();
    assert!(compare(&p, &[o.clone(), o])
        .unwrap_err()
        .to_string()
        .contains("Two observations"));
}

#[test]
fn the_report_counts_its_discrepancies_and_names_fixtures() {
    let p = prediction("worker-kill", 3);
    let o = Observation::parse(&with_sha(&agree(), &"a".repeat(64))).unwrap();
    let d = compare(&p, std::slice::from_ref(&o)).unwrap();
    let json = d.to_json(
        &p,
        ("p.json", &"c".repeat(64)),
        &[(o, "o.json".into(), "d".repeat(64))],
    );
    assert_eq!(
        json.get("schema").and_then(Json::as_str),
        Some(DIFFERENTIAL)
    );
    assert_eq!(json.get("discrepancies").and_then(Json::as_int), Some(0));
    let observation = &json.get("observations").and_then(Json::as_array).unwrap()[0];
    assert_eq!(
        observation.get("evidence_class").and_then(Json::as_str),
        Some(FIXTURE_CLASS)
    );
    let summary = json.get("summary").unwrap();
    let total: i128 = VERDICTS
        .iter()
        .map(|v| summary.get(v).and_then(Json::as_int).unwrap())
        .sum();
    assert_eq!(total as usize, d.verdicts.len());
}

/// ADR-0053 E3: the exit code `cmesh wait --json` documents is derived from the outcome, only for one finished batch
/// job.
#[test]
fn the_exit_code_is_derived_from_one_finished_batch_job() {
    assert_eq!(exit_code("1:SSSS", true), ("pass", Some(0)));
    assert_eq!(exit_code("1:SSFS", true), ("pass", Some(2)));
    assert_eq!(exit_code("1:CCCCCC", true), ("pass", Some(2)));
    assert_eq!(exit_code("1:F", true), ("pass", Some(2)));
    // Unfinished, several jobs, a service, nothing: no exit code to predict.
    assert_eq!(exit_code("1:SSRS", true), ("not_exercised", None));
    assert_eq!(exit_code("1:SS 2:SS", true), ("not_exercised", None));
    assert_eq!(exit_code("1:C", false), ("not_exercised", None));
    assert_eq!(exit_code("none", true), ("not_exercised", None));
    assert_eq!(exit_code("1:", true), ("not_exercised", None));
}

/// ADR-0053 E3: `harness_only` is read strictly.
#[test]
fn harness_only_is_read_strictly() {
    let with = |list: &str| {
        agree().replacen(
            "\"runs\": [",
            &format!("\"harness_only\": {list},\n  \"runs\": ["),
            1,
        )
    };
    assert_eq!(
        Observation::parse(&with("[\"s7-no-check-descendants\"]"))
            .unwrap()
            .harness_only,
        ["s7-no-check-descendants"]
    );
    assert!(Observation::parse(&agree())
        .unwrap()
        .harness_only
        .is_empty());
    for bad in [
        "[\"a\", \"a\"]",
        "[1]",
        "[\"\"]",
        "\"s7\"",
        "[\"has space\"]",
    ] {
        assert!(Observation::parse(&with(bad)).is_err(), "{bad}");
    }
}

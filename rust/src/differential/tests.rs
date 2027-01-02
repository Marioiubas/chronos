//! Tests of ADR-0052's formats and verdicts: the outcome rebuilt from a trace, a prediction that reads back as written,
//! strict observation files, and every verdict `compare` can give.

use super::*;
use crate::computemesh::outcome::{exit_code, exit_code_of, outcome};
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

/// CodeProof has a model of its own, so its observations are read, but never against another system's prediction.
#[test]
fn one_systems_runs_are_not_compared_with_anothers_prediction() {
    let text = agree().replacen("\"name\": \"computemesh\"", "\"name\": \"codeproof\"", 1);
    let other = Observation::parse(&text).unwrap();
    let error = compare(&prediction("worker-kill", 2), &[other]).unwrap_err();
    let says = "ran codeproof, but the prediction models computemesh";
    assert!(error.to_string().contains(says), "{error}");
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
        ("\"name\": \"computemesh\"", "\"name\": \"aegisq\""),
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

#[test]
fn an_rc3_prediction_compares_only_with_observations_of_rc3() {
    // ADR-0053 E1: the same batch rules, read against 101532e, give a prediction whose system revision is rc.3's.
    let mut s = scenario("worker-kill");
    s.version = crate::computemesh::Version::V1_3_0Rc3;
    let run = mesh::run(&s).unwrap();
    let p = Prediction::of(
        "worker-kill",
        s.version.name(),
        s.version.source(),
        "worker-kill.json",
        &"a".repeat(64),
        &[ModelRun::of(&run.report, outcome(run.network.trace()))],
    )
    .unwrap();
    assert_eq!(
        p.system_revision,
        "101532e42e9cbb011858aa4f836abb805122bd1b"
    );
    let sha = "a".repeat(64);
    let v121 = with_sha(&agree(), &sha);
    let rc3 = v121.replacen(
        "4108eea9b005a4f7e371ad1a6b31079a436375e6",
        "101532e42e9cbb011858aa4f836abb805122bd1b",
        1,
    );
    assert_ne!(rc3, v121);
    let refused = compare(&p, &[Observation::parse(&v121).unwrap()])
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("different revision needs its own model"),
        "{refused}"
    );
    assert!(compare(&p, &[Observation::parse(&rc3).unwrap()]).is_ok());
}

#[test]
fn the_rc3_scenario_files_are_the_1_2_1_files_with_only_the_model_changed() {
    // ADR-0053 E2: the harness on 1.3.0-rc.3 carries these files' digests.
    for name in [
        "cancel-running",
        "cancel-then-worker-kill",
        "publish-restart",
        "stale-partition",
        "worker-kill",
        "worker-loss-bound",
        "worker-stop",
    ] {
        let old = std::fs::read_to_string(format!("{DIR}/{name}.json")).unwrap();
        let new = std::fs::read_to_string(format!("{DIR}/1.3.0-rc.3/{name}.json")).unwrap();
        assert_eq!(
            new,
            old.replacen("\"computemesh-1.2.1\"", "\"computemesh-1.3.0-rc.3\"", 1),
            "{name}"
        );
        let s = mesh::CmScenario::from_json(&Json::parse(&new).unwrap()).unwrap();
        assert_eq!(s.version, crate::computemesh::Version::V1_3_0Rc3);
    }
}

fn v2() -> String {
    with_sha(
        &std::fs::read_to_string(format!("{DIR}/worker-kill-fixture-v2.json")).unwrap(),
        &"a".repeat(64),
    )
}

#[test]
fn the_exit_code_follows_from_a_jobs_final_letters_as_cmesh_wait_reports_it() {
    // ADR-0053 E3: 0 succeeded, 2 failed or cancelled; none while a task is pending or running; 1 never predicted.
    for (letters, code) in [
        ("SSS", Some(0)),
        ("SSF", Some(2)),
        ("CCC", Some(2)),
        ("SFC", Some(2)),
        ("SSR", None),
        ("PSS", None),
        ("", None),
    ] {
        assert_eq!(exit_code_of(letters), code, "{letters}");
    }
    assert_eq!(letters_of("1:SS 2:CF", 2), Some("CF"));
    assert_eq!(letters_of("1:SS 2:CF", 3), None);
    assert_eq!(letters_of("none", 1), None);
}

#[test]
fn a_v2_observation_gives_exit_code_and_not_modelled_verdicts() {
    let p = prediction("worker-kill", 20);
    let o = Observation::parse(&v2()).unwrap();
    assert_eq!(o.version, 2);
    assert_eq!(o.runs[0].exit_codes, vec![(1, Some(0))]);
    assert_eq!(o.runs[2].exit_codes, vec![(1, None)]);
    let d = compare(&p, std::slice::from_ref(&o)).unwrap();
    assert_eq!(d.version, 2);
    let find = |run: u64, property: &str| {
        d.verdicts
            .iter()
            .find(|v| v.run == run && v.property == property)
            .unwrap()
    };
    assert_eq!(find(1, EXIT_CODE).verdict, "agree");
    assert_eq!(find(1, EXIT_CODE).predicted, "job 1: 0");
    assert_eq!(find(2, EXIT_CODE).verdict, "discrepancy");
    assert_eq!(find(3, EXIT_CODE).verdict, "not_observable");
    let s7 = find(1, "s7-no-health-check-descendants");
    assert_eq!(
        (s7.verdict, s7.kind.as_str()),
        ("not_modelled", HARNESS_ONLY)
    );
    assert!(s7.predicted.starts_with("not modelled; documented: "));
    // A harness-only failure is shown, but it is no discrepancy with the model: only run 2's exit code is.
    assert_eq!(find(2, "s7-no-health-check-descendants").observed, "fail");
    assert_eq!(d.discrepancies(), 1);
    assert_eq!(d.harness_only_failures(), 1);
    let json = d.to_json(
        &p,
        ("p.json", &"c".repeat(64)),
        &[(o, "o.json".into(), "d".repeat(64))],
    );
    assert_eq!(
        json.get("schema").and_then(Json::as_str),
        Some(DIFFERENTIAL_2)
    );
    assert_eq!(
        json.get("harness_only_failures").and_then(Json::as_int),
        Some(1)
    );
    let summary = json.get("summary").unwrap();
    let total: i128 = VERDICTS_2
        .iter()
        .map(|v| summary.get(v).and_then(Json::as_int).unwrap())
        .sum();
    assert_eq!(total as usize, d.verdicts.len());
    assert_eq!(summary.get("not_modelled").and_then(Json::as_int), Some(2));
    let limits = json.get("limitations").and_then(Json::as_array).unwrap();
    assert_eq!(
        limits.len(),
        DIFFERENTIAL_LIMITATIONS.len() + DIFFERENTIAL_2_LIMITATIONS.len()
    );
}

#[test]
fn a_comparison_of_v1_files_alone_stays_v1() {
    let p = prediction("worker-kill", 3);
    let o = Observation::parse(&with_sha(&agree(), &"a".repeat(64))).unwrap();
    assert_eq!(o.version, 1);
    assert!(o
        .runs
        .iter()
        .all(|r| r.exit_codes.is_empty() && r.harness_only.is_empty()));
    let d = compare(&p, std::slice::from_ref(&o)).unwrap();
    assert_eq!(d.version, 1);
    let json = d.to_json(
        &p,
        ("p.json", &"c".repeat(64)),
        &[(o.clone(), "o.json".into(), "d".repeat(64))],
    );
    let Some(Json::Object(summary)) = json.get("summary") else {
        panic!("no summary")
    };
    assert_eq!(
        summary.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
        VERDICTS
    );
    assert!(json.get("harness_only_failures").is_none());
    // With a /2 file beside it, the whole report is /2.
    let o2 = Observation::parse(&v2()).unwrap();
    assert_eq!(compare(&p, &[o, o2]).unwrap().version, 2);
}

#[test]
fn a_v2_observation_is_read_strictly() {
    let text = v2();
    assert!(Observation::parse(&text).is_ok());
    for (from, to) in [
        ("\"exit_codes\": {\"1\": 0}", "\"exit_codes\": {\"1\": 256}"),
        ("\"exit_codes\": {\"1\": 0}", "\"exit_codes\": {\"1\": -1}"),
        ("\"exit_codes\": {\"1\": 0}", "\"exit_codes\": {\"01\": 0}"),
        ("\"exit_codes\": {\"1\": 0}", "\"exit_codes\": {\"0\": 0}"),
        (
            "\"exit_codes\": {\"1\": 0}",
            "\"exit_codes\": {\"1\": \"0\"}",
        ),
        ("\"exit_codes\": {\"1\": 0}", "\"exit_codes\": [0]"),
        ("\"exit_codes\": {\"1\": 0},", ""),
        ("\"harness_only\": {}", "\"harness_only\": []"),
        ("\"observed\": \"pass\"", "\"observed\": \"passed\""),
        ("\"documented\": \"failure", "\"documentation\": \"failure"),
        (
            "\"s7-no-health-check-descendants\": {\n          \"documented\"",
            "\"h4-no-orphans\": {\n          \"documented\"",
        ),
        ("chronos-observation/2", "chronos-observation/3"),
    ] {
        assert!(text.contains(from), "{from}");
        let bad = text.replacen(from, to, 1);
        assert!(
            Observation::parse(&bad).is_err(),
            "accepted after {from} -> {to}"
        );
    }
    // The new keys belong to /2: a /1 file that carries them is refused.
    let v1 = text.replacen("chronos-observation/2", "chronos-observation/1", 1);
    assert!(Observation::parse(&v1)
        .unwrap_err()
        .to_string()
        .contains("Unknown key"));
}

#[test]
fn compare_refuses_an_exit_code_or_harness_only_property_it_cannot_place() {
    let p = prediction("worker-kill", 3);
    let refused = |text: &str| {
        let o = Observation::parse(text).unwrap();
        compare(&p, &[o]).unwrap_err().to_string()
    };
    assert!(
        refused(&v2().replacen("{\"1\": 1}", "{\"2\": 1}", 1)).contains("no predicted outcome has")
    );
    assert!(refused(&v2().replacen(
        "\"s7-no-health-check-descendants\"",
        "\"i4-unique-leases\"",
        1
    ))
    .contains("the model checks it"));
}

#[test]
fn an_exit_code_the_outcomes_do_not_give_is_a_discrepancy() {
    // The mutation check of ADR-0053's validation: the same observed code, against predictions whose outcomes give
    // another code or none, is a discrepancy; against one that gives it among others, it agrees.
    let base = prediction("worker-kill", 3);
    let o = Observation::parse(&v2()).unwrap();
    let verdict = |outcomes: &[&str]| {
        let mut p = base.clone();
        p.outcomes = outcomes.iter().map(|o| (o.to_string(), 1)).collect();
        let d = compare(&p, std::slice::from_ref(&o)).unwrap();
        let v = d
            .verdicts
            .iter()
            .find(|v| v.run == 1 && v.property == EXIT_CODE)
            .unwrap()
            .clone();
        (v.predicted, v.verdict)
    };
    assert_eq!(verdict(&["1:SSSSSSSSSSSS"]), ("job 1: 0".into(), "agree"));
    assert_eq!(
        verdict(&["1:SSSSSSSSSSSF"]),
        ("job 1: 2".into(), "discrepancy")
    );
    assert_eq!(
        verdict(&["1:SSSSSSSSSSSR"]),
        ("job 1: unfinished".into(), "discrepancy")
    );
    assert_eq!(
        verdict(&["1:SSSSSSSSSSSF", "1:SSSSSSSSSSSS"]),
        ("job 1: 0 | 2".into(), "agree")
    );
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

/// ADR-0063: `/2` keeps `harness_only` in each run, so the `/1` list is refused there and there is one way to write it.
#[test]
fn a_v2_observation_refuses_the_v1_harness_only_list() {
    let text = v2().replacen(
        "\"runs\": [",
        "\"harness_only\": [\"s7-no-check-descendants\"],\n  \"runs\": [",
        1,
    );
    let e = Observation::parse(&text).unwrap_err().to_string();
    assert!(e.contains("gives harness_only in each run"), "{e}");
}

/// ADR-0063: a prediction with an `exit-code` property (rc.4 to rc.9) and a `/2` observation: the code is compared job
/// by job, and the property is not reported a second time as unseen.
#[test]
fn a_v2_exit_code_answers_a_predicted_exit_code_property_once() {
    let p = prediction("worker-kill", 3);
    let mut with_property = p.clone();
    with_property.properties.push(PredictedProperty {
        id: EXIT_CODE.into(),
        kind: "invariant".into(),
        pass: 3,
        fail: 0,
        not_exercised: 0,
    });
    let o = Observation::parse(&v2()).unwrap();
    let observed: Vec<u64> = o
        .runs
        .iter()
        .filter(|r| !r.exit_codes.is_empty())
        .map(|r| r.run)
        .collect();
    assert!(!observed.is_empty());
    let of = |prediction: &Prediction| -> Vec<Verdict> {
        compare(prediction, std::slice::from_ref(&o))
            .unwrap()
            .verdicts
            .into_iter()
            .filter(|v| v.property == EXIT_CODE && observed.contains(&v.run))
            .collect()
    };
    assert_eq!(of(&p), of(&with_property));
    assert!(of(&p).iter().all(|v| v.kind == EXIT_CODE));
}

/// A repository that uses SHA-256 names a commit with 64 hex digits (ADR-0073). Nothing between or beside is a name.
#[test]
fn a_revision_is_a_whole_object_name_of_either_kind() {
    for (digits, whole) in [
        (39, false),
        (40, true),
        (41, false),
        (63, false),
        (64, true),
        (65, false),
    ] {
        let source = format!("lamp@{} (main)", "a".repeat(digits));
        let read = super::revision_of(&source);
        assert_eq!(read.is_ok(), whole, "{digits}");
        if let Ok(revision) = read {
            assert_eq!(revision, "a".repeat(digits));
        }
    }
}

fn names(prediction: &Prediction, o: &Observation) -> Vec<String> {
    let all = unseen(prediction, &o.runs[0]).unwrap();
    all.into_iter().map(|u| u.what).collect()
}

/// ADR-0074: an exit code is missing if the run's own outcome says that the job ended, and only then.
#[test]
fn an_exit_code_is_missed_where_the_job_ended() {
    let p = prediction("worker-kill", 20);
    let run = |outcome: &str, codes: &[(u64, Option<i64>)]| {
        let mut o = Observation::parse(&v2()).unwrap();
        o.runs[0].outcome = Some(outcome.into());
        o.runs[0].exit_codes = codes.to_vec();
        names(&p, &o).contains(&EXIT_CODE.to_string())
    };
    assert!(!run("1:S", &[(1, Some(0))]));
    assert!(run("1:S", &[(1, None)]));
    assert!(run("1:S", &[]));
    assert!(run("1:S 2:C", &[(1, Some(0))]));
    assert!(!run("1:S 2:C", &[(1, Some(0)), (2, Some(2))]));
    // A job that still runs has no exit code.
    assert!(!run("1:R", &[(1, None)]));
    assert!(!run("1:R", &[]));
    assert!(can_be_unseen(&p, EXIT_CODE).unwrap());
    let mut running = p.clone();
    running.outcomes = vec![("1:R".into(), 20)];
    running.properties.push(PredictedProperty {
        id: EXIT_CODE.into(),
        ..p.properties[0].clone()
    });
    assert!(!can_be_unseen(&running, EXIT_CODE).unwrap());

    // The older versions show it as a check or a measurement of their own.
    let mut o = Observation::parse(&v2()).unwrap();
    o.runs[0].outcome = Some("1:S".into());
    o.runs[0].exit_codes.clear();
    let mut as_check = o.clone();
    as_check.runs[0]
        .properties
        .push((EXIT_CODE.into(), "pass".into()));
    assert!(!names(&p, &as_check).contains(&EXIT_CODE.to_string()));
    o.runs[0].measurements.push((WAIT_EXIT_CODE.into(), 0));
    assert!(!names(&p, &o).contains(&EXIT_CODE.to_string()));
}

/// ADR-0074: every check and every measurement that the prediction names.
#[test]
fn what_a_run_does_not_show_is_named() {
    let mut p = prediction("worker-kill", 20);
    let mut o = Observation::parse(&v2()).unwrap();
    let run = &mut o.runs[0];
    run.outcome = Some("1:R".into());
    run.properties = p
        .properties
        .iter()
        .map(|q| (q.id.clone(), "not_exercised".into()))
        .collect();
    run.measurements = p.measurements.iter().map(|m| (m.0.clone(), 0)).collect();
    p.measurements.push(("overlap_ticks".into(), 0, 9));
    p.measurements.push((WAIT_EXIT_CODE.into(), 0, 0));
    assert_eq!(names(&p, &o), [""; 0]);

    // The model failed the first in one run of 20, and never judged the second.
    let counts = [(10, 1, 9), (0, 0, 20)];
    for (q, (pass, fail, not_exercised)) in p.properties.iter_mut().zip(counts) {
        (q.pass, q.fail, q.not_exercised) = (pass, fail, not_exercised);
    }
    let run = &mut o.runs[0];
    run.properties[0].1 = "not_observable".into();
    let second = run.properties.remove(1).0;
    let third = run.measurements.remove(0).0;
    let found = unseen(&p, run).unwrap();
    let found: Vec<(&str, bool, bool)> = found
        .iter()
        .map(|u| (u.what.as_str(), u.measurement, u.failure))
        .collect();
    let first = p.properties[0].id.as_str();
    let wanted = [
        (first, false, true),
        (second.as_str(), false, false),
        (third.as_str(), true, false),
    ];
    assert_eq!(found, wanted);
    for what in [first, &second, &third] {
        assert!(can_be_unseen(&p, what).unwrap(), "{what}");
    }
    for what in ["overlap_ticks", WAIT_EXIT_CODE, OUTCOME, "no-such-check"] {
        assert!(!can_be_unseen(&p, what).unwrap(), "{what}");
    }
}

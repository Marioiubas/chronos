//! The envelope's status rules (ADR-0050) on small hand-written manifests and reports.

use super::*;

const CLEAN: &str = "5ed71c4b6b35b24a90136c257d0701867a4f905c";

fn manifest(tree: &str, revision: &str) -> Json {
    let scenario = r#"{"schema":"chronos-scenario/1","name":"t","model":"computemesh-1.2.1","scenario":"worker-process-crash","seed":7}"#;
    Json::parse(&format!(
        r#"{{"command":"scenario","experiment":"t","identity":{{"scenario_file":{{"file":"t.json","sha256":"ab","text":{}}},"model_source":"computemesh@x"}},
        "identity_sha256":"i","results_sha256":"r",
        "results":{{"artifacts":[{{"path":"t-trace.jsonl","kind":"trace-json-lines","sha256":"tt","events":90}}]}},
        "build":{{"revision":"{revision}","tree":"{tree}","sources":"s","rustc_release":"1.97.0"}}}}"#,
        Json::str(scenario).compact()
    ))
    .unwrap()
}

fn report(statuses: &[(&str, &str, &str)]) -> Json {
    let checks: Vec<String> = statuses
        .iter()
        .map(|(id, kind, status)| {
            let violations = if *status == "fail" {
                r#"[{"message":"t=8 something broke"}]"#
            } else {
                "[]"
            };
            format!(
                r#"{{"id":"{id}","kind":"{kind}","status":"{status}","violations":{violations}}}"#
            )
        })
        .collect();
    Json::parse(&format!(
        r#"{{"verdict":"x","checks":[{}]}}"#,
        checks.join(",")
    ))
    .unwrap()
}

fn build(manifest: &Json, report: &Json, bind: Option<(&str, &str)>) -> Result<Json> {
    envelope(&Input {
        manifest_file: "t-scenario-evidence.json",
        manifest_sha256: "cafe",
        manifest,
        invariants: Some(report),
        cells: None,
        bind,
    })
}

fn status(json: &Json) -> String {
    json.get("status")
        .and_then(Json::as_str)
        .unwrap()
        .to_string()
}

fn title(json: &Json) -> String {
    json.get("title")
        .and_then(Json::as_str)
        .unwrap()
        .to_string()
}

#[test]
fn a_failed_invariant_is_a_fail_whatever_the_build() {
    let r = report(&[("i1", "invariant", "pass"), ("i2", "invariant", "fail")]);
    for m in [manifest("clean", CLEAN), manifest("dirty", CLEAN)] {
        let e = build(&m, &r, None).unwrap();
        assert_eq!(status(&e), "fail");
        assert!(title(&e).starts_with(
            "Chronos FAIL · simulation of computemesh-1.2.1 · t · seed 7 · 1 invariant failed"
        ));
    }
}

#[test]
fn a_pass_needs_an_exercised_invariant_and_a_rebuildable_build() {
    let held = report(&[
        ("i1", "invariant", "pass"),
        ("i2", "invariant", "not_exercised"),
    ]);
    let e = build(&manifest("clean", CLEAN), &held, None).unwrap();
    assert_eq!(status(&e), "pass");
    assert_eq!(
        title(&e),
        "Chronos PASS · simulation of computemesh-1.2.1 · t · seed 7 · 1 invariant held, 1 not exercised · simulated, not observed"
    );
    let dirty = build(&manifest("dirty", CLEAN), &held, None).unwrap();
    assert_eq!(status(&dirty), "inconclusive");
    assert!(title(&dirty).contains("built from an unclean tree"));
    assert_eq!(
        status(&build(&manifest("clean", "unknown"), &held, None).unwrap()),
        "inconclusive"
    );
    let none = report(&[("i1", "invariant", "not_exercised")]);
    let e = build(&manifest("clean", CLEAN), &none, None).unwrap();
    assert_eq!(status(&e), "inconclusive");
    assert!(title(&e).contains("no invariant exercised"));
}

#[test]
fn hypotheses_are_listed_and_never_change_the_status() {
    let r = report(&[
        ("i1", "invariant", "pass"),
        ("h4-no-orphans", "hypothesis", "fail"),
    ]);
    let e = build(&manifest("clean", CLEAN), &r, None).unwrap();
    assert_eq!(status(&e), "pass");
    assert!(title(&e).contains("1 hypothesis failed (reported only)"));
    let failing = e
        .get("detail")
        .and_then(|d| d.get("invariants"))
        .and_then(|i| i.get("failing"))
        .unwrap();
    let first = &failing.as_array().unwrap()[0];
    assert_eq!(first.get("kind").and_then(Json::as_str), Some("hypothesis"));
    assert_eq!(
        first.get("first").and_then(Json::as_str),
        Some("t=8 something broke")
    );
}

#[test]
fn the_envelope_has_exactly_the_six_fields_and_the_subject_names_a_simulation() {
    let r = report(&[("i1", "invariant", "pass")]);
    let e = build(&manifest("clean", CLEAN), &r, None).unwrap();
    let Json::Object(fields) = &e else { panic!() };
    let keys: Vec<&str> = fields.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        ["source", "subject", "kind", "status", "title", "detail"]
    );
    assert_eq!(e.get("source").and_then(Json::as_str), Some("chronos"));
    assert_eq!(
        e.get("subject").and_then(Json::as_str),
        Some("simulation:computemesh-1.2.1/t")
    );
    assert_eq!(e.get("kind").and_then(Json::as_str), Some("simulation_run"));
    let detail = e.get("detail").unwrap();
    assert_eq!(detail.get("spec").and_then(Json::as_str), Some(SPEC));
    assert_eq!(
        detail.get("evidence_class").and_then(Json::as_str),
        Some("simulated result")
    );
    assert!(detail.get("binds").is_none());
    assert_eq!(
        detail.get("replay").and_then(Json::as_str),
        Some("chronos scenario t.json DIR")
    );
}

#[test]
fn bind_names_the_commit_and_the_manifest_and_needs_a_rebuildable_build() {
    let r = report(&[("i1", "invariant", "pass")]);
    let e = build(
        &manifest("clean", CLEAN),
        &r,
        Some(("/repo", "/out/t-scenario-evidence.json")),
    )
    .unwrap();
    let binds = e.get("detail").and_then(|d| d.get("binds")).unwrap();
    assert_eq!(
        binds
            .get("git")
            .and_then(|g| g.get("repo"))
            .and_then(Json::as_str),
        Some("/repo")
    );
    assert_eq!(
        binds
            .get("git")
            .and_then(|g| g.get("commit"))
            .and_then(Json::as_str),
        Some(CLEAN)
    );
    assert_eq!(
        binds
            .get("files")
            .and_then(|f| f.get("/out/t-scenario-evidence.json"))
            .and_then(Json::as_str),
        Some("cafe")
    );
    let refused = build(&manifest("dirty", CLEAN), &r, Some(("/repo", "/m")))
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("bind= needs a build from a clean tree"),
        "{refused}"
    );
}

#[test]
fn other_bundles_are_refused_and_names_follow_intelligenceos_rules() {
    let other = Json::parse(r#"{"command":"report","experiment":"x","identity":{}}"#).unwrap();
    let refused = build(&other, &report(&[]), None).unwrap_err().to_string();
    assert!(
        refused.contains("envelopes are written for scenario, explore, and minimize bundles"),
        "{refused}"
    );
    assert!(valid_name("simulation_run") && valid_name("chronos"));
    assert!(!valid_name("Simulation Run") && !valid_name("") && !valid_name(&"a".repeat(65)));
}

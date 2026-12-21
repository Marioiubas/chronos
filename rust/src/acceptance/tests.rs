//! Unit tests of the CodeProof acceptance format (ADR-0048): verdicts, ids, times, TOML strings, and contract judging.

use super::*;
use crate::digest::sha256::hex_digest;

#[test]
fn the_overall_verdict_follows_codeproofs_rule() {
    assert_eq!(overall(&["pass", "info"]), "pass");
    assert_eq!(overall(&["pass", "fail", "inconclusive"]), "fail");
    assert_eq!(overall(&["pass", "inconclusive"]), "inconclusive");
    assert_eq!(overall(&["info", "info"]), "inconclusive");
    assert_eq!(overall(&[]), "inconclusive");
}

#[test]
fn ids_and_subjects_are_dotted_and_named_for_the_code_that_ran() {
    assert_eq!(
        check_id("power", "election-safety"),
        "chronos.power.election-safety"
    );
    assert_eq!(
        contract_check_id("power", "election-safety", Expect::Fixed),
        "chronos.contract.power.election-safety.fixed"
    );
    assert_eq!(subject_name("raft"), "chronos/raft");
    assert_eq!(
        subject_name("computemesh-1.2.1"),
        "chronos/computemesh-1.2.1-model"
    );
}

#[test]
fn times_are_strict_utc_seconds() {
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(rfc3339(1_797_768_000), "2026-12-20T12:00:00Z");
    assert!(valid_rfc3339("2026-12-20T12:00:00Z"));
    for bad in [
        "2026-12-20 12:00:00Z",
        "2026-12-20T12:00:00",
        "2026-12-20T12:00:00+01:00",
        "2026-13-20T12:00:00Z",
        "2026-12-32T12:00:00Z",
        "2026-12-20T24:00:00Z",
        "2026-12-20T12:60:00Z",
        "2026-12-20T12:00:00.5Z",
        "",
    ] {
        assert!(!valid_rfc3339(bad), "{bad}");
    }
}

#[test]
fn toml_strings_escape_quotes_backslashes_and_controls() {
    assert_eq!(toml_string("plain"), "\"plain\"");
    assert_eq!(
        toml_string("a\"b\\c\nd\te\u{1}"),
        "\"a\\\"b\\\\c\\nd\\te\\u0001\""
    );
}

#[test]
fn expect_takes_three_words() {
    assert_eq!(Expect::parse("fixed").unwrap(), Expect::Fixed);
    assert_eq!(Expect::parse("detected").unwrap().word(), "detected");
    assert_eq!(Expect::parse("exercised").unwrap(), Expect::Exercised);
    assert!(Expect::parse("passing").is_err());
}

fn contract_json(expect: &str, kind: &str, scenario: &str, policy: &str) -> Json {
    Json::object([
        ("schema", Json::str(CONTRACT_SCHEMA)),
        ("name", Json::str("power")),
        ("expect", Json::str(expect)),
        (
            "scenario_file",
            Json::object([
                ("file", Json::str(SCENARIO_FILE)),
                ("sha256", Json::str(hex_digest(scenario.as_bytes()))),
            ]),
        ),
        (
            "captured",
            Json::object([("trace_sha256", Json::str("aa"))]),
        ),
        (
            "checks",
            Json::Array(vec![Json::object([
                ("id", Json::str("chronos.power.c")),
                (
                    "contract_id",
                    Json::str(format!("chronos.contract.power.c.{expect}")),
                ),
                ("check", Json::str("c")),
                ("kind", Json::str(kind)),
            ])]),
        ),
        (
            "policy",
            Json::object([
                ("file", Json::str(POLICY_FILE)),
                ("sha256", Json::str(hex_digest(policy.as_bytes()))),
            ]),
        ),
    ])
}

fn report_with(verdict: &str, violations: u64) -> Json {
    Json::object([
        ("tool_version", Json::str("chronos-rust 0.1.0 (r)")),
        (
            "subject",
            Json::object([
                ("kind", Json::str("software")),
                ("name", Json::str("chronos/raft")),
            ]),
        ),
        (
            "checks",
            Json::Array(vec![Json::object([
                ("id", Json::str("chronos.power.c")),
                ("verdict", Json::str(verdict)),
                (
                    "measurements",
                    Json::object([("violations", Json::int(violations))]),
                ),
                (
                    "attributes",
                    Json::object([("trace_sha256", Json::str("aa"))]),
                ),
                (
                    "reasons",
                    Json::Array(vec![Json::str("counterexample: t=1 n1: x")]),
                ),
            ])]),
        ),
        ("sources", Json::Array(vec![])),
        ("limitations", Json::Array(vec![Json::str(SIMULATED)])),
    ])
}

fn met(expect: &str, kind: &str, verdict: &str, violations: u64) -> bool {
    let contract = contract_json(expect, kind, "s", "p");
    let judged = judge(&contract, &report_with(verdict, violations)).unwrap();
    assert_eq!(judged.len(), 1);
    judged[0].met
}

#[test]
fn each_expectation_is_judged_by_what_the_run_observed() {
    assert!(met("detected", "invariant", "fail", 1));
    assert!(!met("detected", "invariant", "pass", 0));
    assert!(met("detected", "hypothesis", "info", 2));
    assert!(!met("detected", "hypothesis", "info", 0));
    assert!(met("fixed", "invariant", "pass", 0));
    assert!(!met("fixed", "invariant", "fail", 1));
    // An unexercised invariant has nothing to show: it does not meet expect=fixed.
    assert!(!met("fixed", "invariant", "info", 0));
    assert!(met("fixed", "hypothesis", "info", 0));
    assert!(!met("fixed", "hypothesis", "info", 3));
}

fn met_observed(kind: &str, verdict: &str, observations: u64, violations: u64) -> bool {
    let contract = contract_json("exercised", kind, "s", "p");
    let mut report = report_with(verdict, violations);
    if let Json::Object(fields) = &mut report {
        for (k, v) in fields.iter_mut() {
            if k == "checks" {
                if let Json::Array(checks) = v {
                    if let Json::Object(c) = &mut checks[0] {
                        for (ck, cv) in c.iter_mut() {
                            if ck == "measurements" {
                                *cv = Json::object([
                                    ("observations", Json::int(observations)),
                                    ("violations", Json::int(violations)),
                                ]);
                            }
                        }
                    }
                }
            }
        }
    }
    judge(&contract, &report).unwrap()[0].met
}

#[test]
fn exercised_needs_an_observation_and_no_violation() {
    assert!(met_observed("invariant", "pass", 2, 0));
    // The old fault of ADR-0054: the check never ran.
    assert!(!met_observed("invariant", "info", 0, 0));
    assert!(!met_observed("invariant", "fail", 2, 1));
    assert!(met_observed("hypothesis", "info", 3, 0));
    assert!(!met_observed("hypothesis", "info", 0, 0));
    assert!(!met_observed("hypothesis", "info", 3, 1));
}

#[test]
fn a_contracted_check_missing_from_the_run_is_not_met() {
    let contract = contract_json("fixed", "invariant", "s", "p");
    let empty = Json::object([("checks", Json::Array(vec![]))]);
    let judged = judge(&contract, &empty).unwrap();
    assert!(!judged[0].met);
    assert_eq!(judged[0].observed, "missing from the report");
}

const POLICY: &str = "[policy]\nname = \"x\"\n\n[[rules]]\nid = \"r\"\nchecks = \"chronos.contract.power.c.fixed\"\n";

#[test]
fn a_changed_scenario_or_policy_is_refused() {
    let contract = contract_json("fixed", "invariant", "scenario", POLICY);
    assert!(check_contract_files(&contract, "scenario", POLICY).is_ok());
    let changed = check_contract_files(&contract, "scenario!", POLICY)
        .unwrap_err()
        .to_string();
    assert!(changed.contains("scenario.json was changed"), "{changed}");
    let changed = check_contract_files(&contract, "scenario", &format!("{POLICY} "))
        .unwrap_err()
        .to_string();
    assert!(
        changed.contains("codeproof.policy.toml was changed"),
        "{changed}"
    );
    let other = Json::object([("schema", Json::str("chronos-contract/0"))]);
    assert!(check_contract_files(&other, "scenario", POLICY).is_err());
}

#[test]
fn a_contract_whose_mode_does_not_match_its_pinned_policy_is_refused() {
    let detected = POLICY.replace(".fixed", ".detected");
    // Saved as fixed, edited to detected: the policy still names the fixed check.
    let edited = contract_json("detected", "invariant", "scenario", POLICY);
    let refused = check_contract_files(&edited, "scenario", POLICY)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("has no rule for chronos.contract.power.c.detected"),
        "{refused}"
    );
    let consistent = contract_json("detected", "invariant", "scenario", &detected);
    assert!(check_contract_files(&consistent, "scenario", &detected).is_ok());
    let two = format!("{detected}\n[[rules]]\nid = \"s\"\nchecks = \"other\"\n");
    let extra = contract_json("detected", "invariant", "scenario", &two);
    assert!(check_contract_files(&extra, "scenario", &two).is_err());
}

#[test]
fn the_contract_report_passes_exactly_the_checks_that_met_their_expectation() {
    let contract = contract_json("detected", "invariant", "s", "p");
    for (verdict, violations, expected) in [("fail", 1, "pass"), ("pass", 0, "fail")] {
        let run = report_with(verdict, violations);
        let judged = judge(&contract, &run).unwrap();
        let report = contract_report(
            &contract,
            "cc",
            &run,
            "power-acceptance.json",
            "dd",
            &judged,
            "2026-12-20T12:00:00Z",
        )
        .unwrap();
        assert_eq!(report.get("verdict").and_then(Json::as_str), Some(expected));
        let check = &report.get("checks").and_then(Json::as_array).unwrap()[0];
        assert_eq!(
            check.get("id").and_then(Json::as_str),
            Some("chronos.contract.power.c.detected")
        );
        assert_eq!(check.get("verdict").and_then(Json::as_str), Some(expected));
        assert_eq!(check.get("kind").and_then(Json::as_str), Some("observed"));
        let attributes = check.get("attributes").unwrap();
        assert_eq!(
            attributes.get("trace_as_captured").and_then(Json::as_str),
            Some("yes")
        );
        assert_eq!(
            attributes.get("contract_sha256").and_then(Json::as_str),
            Some("cc")
        );
        let limitations = report.get("limitations").and_then(Json::as_array).unwrap();
        assert_eq!(limitations[0].as_str(), Some(CONTRACT_LIMITATION));
        assert!(report.get("seal").is_none());
        let sources = report.get("sources").and_then(Json::as_array).unwrap();
        assert_eq!(
            sources[0].get("kind").and_then(Json::as_str),
            Some("chronos-contract")
        );
        assert_eq!(
            sources[1].get("digest").and_then(Json::as_str),
            Some("sha256:dd")
        );
    }
    let run = report_with("fail", 1);
    let judged = judge(&contract, &run).unwrap();
    assert!(contract_report(&contract, "cc", &run, "f", "dd", &judged, "yesterday").is_err());
}

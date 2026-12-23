//! Tests of `envelope` (ADR-0050) on real bundles: IntelligenceOS's envelope v1 rules, determinism, and refusals.

use super::envelope_run::envelope;
use super::explore_run::{explore, minimize};
use super::scenario_run::{open, run};
use crate::evidence::json::Json;
use crate::provenance;
use std::fs;
use std::path::{Path, PathBuf};

const SCENARIOS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/scenarios");
const BENCHMARKS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/benchmarks");

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chronos-envelope-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn s(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'))
}

fn hex(text: &str, lengths: &[usize]) -> bool {
    lengths.contains(&text.len()) && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// The rules of IntelligenceOS's `schemas/evidence-envelope.v1.schema.json` at `cc06e28`, checked by hand.
fn assert_envelope_v1(text: &str) -> Json {
    let json = Json::parse(text).unwrap();
    let Json::Object(fields) = &json else {
        panic!("not an object: {text}")
    };
    for (key, _) in fields {
        assert!(
            ["source", "subject", "kind", "status", "title", "detail"].contains(&key.as_str()),
            "unknown top-level field {key}"
        );
    }
    let field = |k: &str| {
        json.get(k)
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("{k} missing"))
    };
    assert!(name_ok(field("source")) && name_ok(field("kind")));
    assert!(!field("subject").trim().is_empty());
    assert!(["pass", "fail", "inconclusive", "info"].contains(&field("status")));
    field("title");
    if let Some(binds) = json.get("detail").and_then(|d| d.get("binds")) {
        if let Some(git) = binds.get("git") {
            assert!(git.get("repo").and_then(Json::as_str).is_some());
            let commit = git.get("commit").and_then(Json::as_str).unwrap();
            assert!(hex(commit, &[40, 64]) && commit.chars().all(|c| !c.is_ascii_uppercase()));
        }
        if let Some(Json::Object(files)) = binds.get("files") {
            for (_, sha) in files {
                assert!(hex(sha.as_str().unwrap(), &[64]));
            }
        }
    }
    json
}

fn written(dir: &Path) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            (
                p.file_name().unwrap().to_string_lossy().to_string(),
                fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn scenario_explore_and_minimize_bundles_become_valid_deterministic_envelopes() {
    let dir = scratch("all");
    let build = provenance::current();
    run(
        &open(&format!("{SCENARIOS}/computemesh-worker-crash.json")).unwrap(),
        &s(&dir.join("run")),
        &build,
    )
    .unwrap();
    run(
        &open(&format!("{SCENARIOS}/power-later-torn.json")).unwrap(),
        &s(&dir.join("raft")),
        &build,
    )
    .unwrap();
    explore(
        &format!("{BENCHMARKS}/computemesh-worker-crash.json"),
        &s(&dir.join("x")),
        &build,
    )
    .unwrap();
    minimize(
        &s(&dir.join("x/computemesh-worker-crash-r11.json")),
        &s(&dir.join("m")),
        None,
        1,
        &build,
    )
    .unwrap();
    for input in ["run", "raft", "x", "m"] {
        let lines = envelope(&s(&dir.join(input)), &s(&dir.join("e1")), None).unwrap();
        assert!(
            lines
                .last()
                .unwrap()
                .contains("intelos ingest envelope FILE"),
            "{lines:?}"
        );
        envelope(&s(&dir.join(input)), &s(&dir.join("e2")), None).unwrap();
    }
    let first = written(&dir.join("e1"));
    assert_eq!(
        first,
        written(&dir.join("e2")),
        "the same bundles give the same bytes"
    );
    let names: Vec<&str> = first.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "computemesh-worker-crash-explore-envelope.json",
            "computemesh-worker-crash-r11-min-minimize-envelope.json",
            "computemesh-worker-crash-r11-min-scenario-envelope.json",
            "computemesh-worker-crash-scenario-envelope.json",
            "power-later-torn-scenario-envelope.json",
        ]
    );
    let by = |n: &str| assert_envelope_v1(&first.iter().find(|(f, _)| f == n).unwrap().1);
    let status = |j: &Json| j.get("status").and_then(Json::as_str).unwrap().to_string();
    // EXP-0042's torn run loses a leadership: a failed invariant is a fail.
    let raft = by("power-later-torn-scenario-envelope.json");
    assert_eq!(status(&raft), "fail");
    assert_eq!(
        raft.get("subject").and_then(Json::as_str),
        Some("simulation:raft/power-later-torn")
    );
    // The worker crash fails only hypothesis H4: the invariants decide, so pass, or inconclusive from an unclean tree.
    let mesh = by("computemesh-worker-crash-scenario-envelope.json");
    let expected = if build.tree == "clean" {
        "pass"
    } else {
        "inconclusive"
    };
    assert_eq!(status(&mesh), expected);
    assert!(mesh
        .get("title")
        .and_then(Json::as_str)
        .unwrap()
        .contains("hypothesis failed (reported only)"));
    let explored = by("computemesh-worker-crash-explore-envelope.json");
    assert_eq!(status(&explored), "info");
    assert!(explored
        .get("title")
        .and_then(Json::as_str)
        .unwrap()
        .contains("check:h4-no-orphans found in 10 of 40 runs"));
    let cells = explored
        .get("detail")
        .and_then(|d| d.get("cells"))
        .and_then(Json::as_array)
        .unwrap();
    assert_eq!(cells.len(), 4);
    assert_eq!(cells[1].get("found").and_then(Json::as_str), Some("10"));
    assert_eq!(
        status(&by(
            "computemesh-worker-crash-r11-min-minimize-envelope.json"
        )),
        "info"
    );
}

#[test]
fn a_bundle_that_does_not_verify_is_refused_and_nothing_is_written() {
    let dir = scratch("tampered");
    run(
        &open(&format!("{SCENARIOS}/computemesh-partition.json")).unwrap(),
        &s(&dir.join("b")),
        &provenance::current(),
    )
    .unwrap();
    let trace = dir.join("b/computemesh-partition-trace.jsonl");
    let text = fs::read_to_string(&trace).unwrap();
    fs::write(&trace, text.replacen("\"tick\":", "\"tick\": ", 1)).unwrap();
    let error = envelope(&s(&dir.join("b")), &s(&dir.join("out")), None)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("does not verify, so no envelope is written"),
        "{error}"
    );
    assert!(!dir.join("out").exists());
    let error = envelope(&s(&dir), &s(&dir.join("out")), None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no evidence manifest"), "{error}");
}

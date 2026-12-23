//! Tests of `scenario FILE DIR` (ADR-0046): whole runs from scenario files, their determinism, their agreement with the
//! formats they mirror, and `verify-evidence` on their bundles, tampered with or not.

use super::run_commands;
use super::run_file::{Provenance, RunFile};
use super::scenario_run::{open, run, Opened};
use crate::evidence::json::Json;
use crate::evidence::verify::verify;
use crate::network::trace_format;
use crate::provenance;
use crate::target::Outputs;
use std::fs;
use std::path::{Path, PathBuf};

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../src/test/fixtures/lab-session.script"
);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chronos-scenario-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let file = dir.join(name);
    fs::write(&file, text).unwrap();
    file.to_string_lossy().to_string()
}

const PREVOTE: &str = r#"{"schema":"chronos-scenario/1","name":"prevote-lossy","model":"raft","scenario":"raft-prevote","seed":7,"conditions":{"jitter":2,"loss":50},"cluster":"nodes=5 timeout=20-40 heartbeat=12"}"#;
/// A run of EXP-0042 that loses a leadership by design: a server whose vote was not yet synced votes again.
const POWER: &str = r#"{"schema":"chronos-scenario/1","name":"power-later-torn","model":"raft","scenario":"power-loss-election","seed":188,"conditions":{"jitter":1,"loss":0},"cluster":"nodes=5 timeout=20-40 heartbeat=8 disk=8 persist=later torn=on"}"#;

fn execute(opened: &Opened, provenance: &Provenance) -> crate::error::Result<Outputs> {
    opened.scenario.run(provenance)
}

#[test]
fn the_same_scenario_gives_the_same_bytes_and_its_run_file_replays() {
    let dir = scratch("same");
    let file = write(&dir, "prevote.json", PREVOTE);
    let opened = open(&file).unwrap();
    let provenance = Provenance::unknown();
    let first = execute(&opened, &provenance).unwrap();
    let second = execute(&open(&file).unwrap(), &provenance).unwrap();
    assert_eq!(first.run_file, second.run_file);
    assert_eq!(first.trace_json, second.trace_json);
    assert_eq!(
        first.report.to_json().pretty(),
        second.report.to_json().pretty()
    );
    assert_eq!(first.report.verdict(), "pass");
    let parsed = RunFile::parse(first.run_file.as_deref().unwrap()).unwrap();
    let replayed = parsed.replay().unwrap();
    assert!(parsed.matches(&replayed), "{}", parsed.compare(&replayed));
    assert_eq!(replayed.digest, first.trace_sha256);
}

#[test]
fn the_json_trace_mirrors_the_text_trace_line_for_line() {
    let dir = scratch("mirror");
    let file = write(&dir, "prevote.json", PREVOTE);
    let outputs = execute(&open(&file).unwrap(), &Provenance::unknown()).unwrap();
    let run = RunFile::parse(outputs.run_file.as_deref().unwrap()).unwrap();
    let text_trace = run.trace.unwrap();
    let lines: Vec<&str> = outputs.trace_json.lines().collect();
    let header = Json::parse(lines[0]).unwrap();
    assert_eq!(
        header.get("schema").unwrap().as_str(),
        Some("chronos-trace-json/1")
    );
    assert_eq!(
        header.get("trace_schema").unwrap().as_str(),
        Some(trace_format::SCHEMA)
    );
    assert_eq!(
        header.get("events").unwrap().as_int(),
        Some(lines.len() as i128 - 1)
    );
    assert_eq!(
        header.get("trace_sha256").unwrap().as_str(),
        Some(outputs.trace_sha256.as_str())
    );
    // The text trace is its header, one line per event, and its footer.
    assert_eq!(text_trace.len(), lines.len() + 1);
    for (i, line) in lines[1..].iter().enumerate() {
        let event = Json::parse(line).unwrap();
        assert_eq!(event.get("seq").unwrap().as_int(), Some(i as i128));
        assert_eq!(
            event.get("line").unwrap().as_str(),
            Some(text_trace[i + 1].as_str())
        );
        let tick = event.get("tick").unwrap().as_int().unwrap();
        assert!(text_trace[i + 1].starts_with(&format!("t={tick} ")));
        let kind = event.get("event").unwrap().as_str().unwrap();
        assert!(
            text_trace[i + 1].contains(&format!(" {kind} "))
                || text_trace[i + 1].ends_with(&format!(" {kind}"))
        );
    }
}

#[test]
fn a_scenario_bundle_verifies_and_a_violation_exits_with_one() {
    let dir = scratch("bundle");
    let build = provenance::current();
    let clean = run(
        &open(&write(&dir, "prevote.json", PREVOTE)).unwrap(),
        dir.join("a").to_str().unwrap(),
        &build,
    )
    .unwrap();
    assert_eq!(clean.status, 0);
    assert!(clean
        .lines
        .last()
        .unwrap()
        .starts_with("# invariants: pass (19 checks"));
    let manifest = dir.join("a/prevote-lossy-scenario-evidence.json");
    let verdict = verify(&manifest, false).unwrap();
    assert!(verdict.problems.is_empty(), "{:?}", verdict.problems);

    let failing = run(
        &open(&write(&dir, "power.json", POWER)).unwrap(),
        dir.join("b").to_str().unwrap(),
        &build,
    )
    .unwrap();
    assert_eq!(failing.status, 1);
    let report =
        Json::parse(&fs::read_to_string(dir.join("b/power-later-torn-invariants.json")).unwrap())
            .unwrap();
    assert_eq!(report.get("verdict").unwrap().as_str(), Some("fail"));
    let failed: Vec<&str> = report
        .get("checks")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c.get("status").unwrap().as_str() == Some("fail"))
        .map(|c| c.get("id").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(failed, ["one-leadership-per-term"]);
    let verdict = verify(
        &dir.join("b/power-later-torn-scenario-evidence.json"),
        false,
    )
    .unwrap();
    assert!(verdict.problems.is_empty(), "{:?}", verdict.problems);
}

#[test]
fn verify_evidence_notices_a_changed_file_of_every_kind() {
    let dir = scratch("tamper");
    let build = provenance::current();
    let out = dir.join("out");
    run(
        &open(&write(&dir, "prevote.json", PREVOTE)).unwrap(),
        out.to_str().unwrap(),
        &build,
    )
    .unwrap();
    let manifest = out.join("prevote-lossy-scenario-evidence.json");
    let original_manifest = fs::read_to_string(&manifest).unwrap();
    for (file, from, to) in [
        ("prevote-lossy.run", "t=0 ", "t=1 "),
        ("prevote-lossy-trace.jsonl", "\"seq\":3,", "\"seq\":4,"),
        (
            "prevote-lossy-invariants.json",
            "\"verdict\": \"pass\"",
            "\"verdict\": \"fail\"",
        ),
    ] {
        let path = out.join(file);
        let original = fs::read_to_string(&path).unwrap();
        assert!(original.contains(from), "{file} lacks {from}");
        fs::write(&path, original.replacen(from, to, 1)).unwrap();
        let verdict = verify(&manifest, false).unwrap();
        assert!(!verdict.problems.is_empty(), "a changed {file} verified");
        fs::write(&path, &original).unwrap();
    }
    // A changed file whose manifest entry is updated to match still fails the kind's own checks.
    let path = out.join("prevote-lossy-invariants.json");
    let original = fs::read_to_string(&path).unwrap();
    let changed = original.replacen("\"verdict\": \"pass\"", "\"verdict\": \"fail\"", 1);
    fs::write(&path, &changed).unwrap();
    let old_digest = crate::digest::sha256::hex_digest(original.as_bytes());
    let new_digest = crate::digest::sha256::hex_digest(changed.as_bytes());
    fs::write(
        &manifest,
        original_manifest.replace(&old_digest, &new_digest),
    )
    .unwrap();
    let problems = verify(&manifest, false).unwrap().problems;
    assert!(
        problems.iter().any(|p| p.contains("with 0 violations")),
        "{problems:?}"
    );
    fs::write(&path, &original).unwrap();
    fs::write(&manifest, &original_manifest).unwrap();
    assert!(verify(&manifest, false).unwrap().problems.is_empty());
}

#[test]
fn a_script_scenario_reads_its_script_beside_the_file_and_records_its_digest() {
    let dir = scratch("script");
    fs::copy(SCRIPT, dir.join("session.script")).unwrap();
    let file = write(
        &dir,
        "lab.json",
        r#"{"schema":"chronos-scenario/1","name":"lab-session","model":"raft","scenario":"script:session.script","seed":3,"conditions":{"jitter":1,"loss":0}}"#,
    );
    let out = dir.join("out");
    let written = run(
        &open(&file).unwrap(),
        out.to_str().unwrap(),
        &provenance::current(),
    )
    .unwrap();
    assert_eq!(written.status, 0, "{:?}", written.lines);
    let manifest =
        Json::parse(&fs::read_to_string(out.join("lab-session-scenario-evidence.json")).unwrap())
            .unwrap();
    let inputs = manifest
        .get("identity")
        .unwrap()
        .get("inputs")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(inputs.len(), 1);
    assert_eq!(
        inputs[0].get("scenario").unwrap().as_str(),
        Some("script:session.script")
    );
    // The run file is a lab run and replays.
    let text = fs::read_to_string(out.join("lab-session.run")).unwrap();
    let outcome = run_commands::replay(
        out.join("lab-session.run").to_str().unwrap(),
        &Provenance::unknown(),
    )
    .unwrap();
    assert_eq!(outcome.status, 0, "{:?}", outcome.lines);
    assert!(text.contains("\nsetup lab "));
    assert!(
        verify(&out.join("lab-session-scenario-evidence.json"), false)
            .unwrap()
            .problems
            .is_empty()
    );
}

#[test]
fn a_missing_script_or_an_unknown_scenario_is_refused_before_anything_runs() {
    let dir = scratch("refused");
    for (scenario, expected) in [
        ("script:missing.script", "missing.script"),
        ("no-such-demo", "no-such-demo"),
    ] {
        let file = write(
            &dir,
            "x.json",
            &PREVOTE.replace(
                r#""scenario":"raft-prevote""#,
                &format!(r#""scenario":"{scenario}""#),
            ),
        );
        match open(&file) {
            Ok(_) => panic!("{scenario} was accepted"),
            Err(error) => assert!(error.to_string().contains(expected), "{error}"),
        }
    }
    assert!(!dir.join("out").exists());
}

const MESH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/scenarios/computemesh-worker-crash.json"
);

#[test]
fn a_computemesh_bundle_has_no_run_file_verifies_and_hypotheses_keep_exit_zero() {
    let dir = scratch("mesh");
    let build = provenance::current();
    let opened = open(MESH).unwrap();
    let provenance = Provenance::of_build(&build);
    let first = execute(&opened, &provenance).unwrap();
    let second = execute(&open(MESH).unwrap(), &provenance).unwrap();
    assert!(first.run_file.is_none());
    assert_eq!(first.trace_json, second.trace_json);
    let written = run(&opened, dir.join("out").to_str().unwrap(), &build).unwrap();
    assert_eq!(
        written.status, 0,
        "hypotheses do not change the exit status"
    );
    assert!(
        written
            .lines
            .iter()
            .any(|l| l.starts_with("# invariants: pass (11 checks")),
        "{:?}",
        written.lines
    );
    assert!(
        written
            .lines
            .iter()
            .any(|l| l.starts_with("# hypotheses: 1 of 4 failed")),
        "{:?}",
        written.lines
    );
    assert!(!dir.join("out/computemesh-worker-crash.run").exists());
    let report = Json::parse(
        &fs::read_to_string(dir.join("out/computemesh-worker-crash-invariants.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(report.get("verdict").unwrap().as_str(), Some("pass"));
    assert_eq!(
        report.get("model").unwrap().as_str(),
        Some("computemesh-1.2.1")
    );
    let header = Json::parse(first.trace_json.lines().next().unwrap()).unwrap();
    assert_eq!(
        header.get("trace_sha256").unwrap().as_str(),
        Some(first.trace_sha256.as_str())
    );
    let manifest = dir.join("out/computemesh-worker-crash-scenario-evidence.json");
    let verdict = verify(&manifest, false).unwrap();
    assert!(verdict.problems.is_empty(), "{:?}", verdict.problems);
    // An edited report (here a hypothesis turned into an invariant) is noticed.
    let path = dir.join("out/computemesh-worker-crash-invariants.json");
    let text = fs::read_to_string(&path).unwrap().replacen(
        r#""kind": "hypothesis""#,
        r#""kind": "invariant""#,
        4,
    );
    fs::write(&path, text).unwrap();
    assert!(!verify(&manifest, false).unwrap().problems.is_empty());
}

//! What the verifier and the `envelope` command refuse. Each forged bundle has its digests recomputed where the forgery
//! needs it, so the check that must catch it is the one about its content.

use chronos::app::envelope_run::envelope;
use chronos::digest::sha256::hex_digest;
use chronos::evidence::verify::{manifests, verify};
use chronos::evidence::{Artifact, Bundle, Json, Runs};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Dir {
    let dir = std::env::temp_dir().join(format!("chronos-refusals-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Dir(dir)
}

/// A copy of the bundle `which` to break.
fn copy(which: &str, name: &str) -> Dir {
    let dir = scratch(name);
    let from = format!("{}/tests/bundles/{which}", env!("CARGO_MANIFEST_DIR"));
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), dir.0.join(entry.file_name())).unwrap();
    }
    dir
}

fn manifest(dir: &Path) -> PathBuf {
    manifests(dir).unwrap().0.remove(0)
}

fn problems(dir: &Path) -> String {
    verify(&manifest(dir), false).unwrap().problems.join("\n")
}

/// Edits one file and makes every digest and size in the manifest match again.
fn forge(dir: &Path, file: &str, edit: impl Fn(&str) -> String) {
    let old = fs::read_to_string(dir.join(file)).unwrap();
    let new = edit(&old);
    assert_ne!(old, new, "the forgery changes nothing");
    fs::write(dir.join(file), &new).unwrap();
    let path = manifest(dir);
    let text = fs::read_to_string(&path).unwrap();
    let text = text
        .replace(&hex_digest(old.as_bytes()), &hex_digest(new.as_bytes()))
        .replace(
            &format!("\"bytes\": {}", old.len()),
            &format!("\"bytes\": {}", new.len()),
        );
    fs::write(&path, reseal(&text)).unwrap();
}

/// Recomputes `results_sha256`.
fn reseal(text: &str) -> String {
    let json = Json::parse(text).unwrap();
    let old = json.get("results_sha256").and_then(Json::as_str).unwrap();
    let new = hex_digest(json.get("results").unwrap().compact().as_bytes());
    text.replace(old, &new)
}

/// The bundle is not verified for `reason`, and `envelope` refuses it and writes nothing.
fn refused(dir: &Path, reason: &str) {
    let found = problems(dir);
    assert!(found.contains(reason), "{reason:?} is not in: {found}");
    let out = dir.join("out");
    let error = envelope(&dir.to_string_lossy(), &out.to_string_lossy(), None).unwrap_err();
    assert!(error.to_string().contains("no envelope is written"));
    assert!(!out.exists());
}

#[test]
fn the_committed_bundles_are_release_evidence() {
    for which in ["pass", "fail"] {
        let dir = copy(which, which);
        let verdict = verify(&manifest(&dir.0), true).unwrap();
        assert_eq!(verdict.problems, Vec::<String>::new());
    }
}

#[test]
fn a_changed_or_missing_file_is_refused() {
    let dir = copy("pass", "changed");
    let trace = dir.0.join("computemesh-worker-crash-r11-min-trace.jsonl");
    let mut bytes = fs::read(&trace).unwrap();
    bytes[100] ^= 1;
    fs::write(&trace, bytes).unwrap();
    refused(&dir.0, "differs from its recorded digest");
    fs::remove_file(&trace).unwrap();
    refused(&dir.0, "cannot be read");
}

#[test]
fn a_failed_run_relabelled_as_a_pass_is_refused() {
    let dir = copy("fail", "relabelled");
    let edit = |text: &str| text.replace("\"verdict\": \"fail\"", "\"verdict\": \"pass\"");
    forge(&dir.0, "power-later-torn-invariants.json", edit);
    let path = manifest(&dir.0);
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, reseal(&edit(&text))).unwrap();
    refused(&dir.0, "says \"pass\" with");
}

#[test]
fn a_shortened_trace_is_refused() {
    let dir = copy("pass", "shortened");
    let cut = |text: &str| {
        let lines: Vec<&str> = text.lines().collect();
        lines[..lines.len() - 1].join("\n") + "\n"
    };
    forge(&dir.0, "computemesh-worker-crash-r11-min-trace.jsonl", cut);
    refused(&dir.0, "events, not the number recorded");
}

#[test]
fn results_or_an_identity_edited_in_the_manifest_are_refused() {
    let dir = copy("pass", "edited");
    let path = manifest(&dir.0);
    let original = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        original.replacen("\"failed\": 0", "\"failed\": 1", 1),
    )
    .unwrap();
    refused(&dir.0, "the results do not match results_sha256");
    fs::write(&path, reseal(&fs::read_to_string(&path).unwrap())).unwrap();
    refused(&dir.0, "not every expected run completed");
    fs::write(&path, original.replacen("\"seed\": 1", "\"seed\": 2", 1)).unwrap();
    refused(&dir.0, "the identity does not match identity_sha256");
}

fn bundle(kind: &'static str, content: &str, runs: Runs) -> Bundle {
    Bundle {
        command: "scenario",
        experiment: "t".into(),
        identity: Json::object([("command", Json::str("scenario"))]),
        runs,
        invariants: Json::object([]),
        rendering: Json::object([]),
        artifacts: vec![Artifact {
            path: "t.dat".into(),
            kind,
            content: content.as_bytes().to_vec(),
            facts: vec![("rows".into(), Json::int(1))],
        }],
        build: chronos::provenance::current(),
        executable: "unknown".into(),
    }
}

const ONE: Runs = Runs {
    expected: 1,
    completed: 1,
    failed: 0,
    cancelled: 0,
};

/// The readers of these kinds arrive later (ADR-0072). Until then such a bundle never verifies.
#[test]
fn a_kind_this_build_cannot_read_is_refused() {
    for kind in [
        "bar-chart",
        "line-chart",
        "prediction",
        "differential-report",
        "campaign-report",
        "scenario-file",
    ] {
        let dir = scratch(kind);
        bundle(kind, "x", ONE).commit(&dir.0).unwrap();
        refused(
            &dir.0,
            &format!("is a {kind}, which this build cannot check"),
        );
    }
    let dir = scratch("invented");
    bundle("invented", "x", ONE).commit(&dir.0).unwrap();
    refused(&dir.0, "is of an unknown kind invented");
}

#[test]
fn a_table_that_names_another_build_is_refused() {
    let dir = scratch("table");
    let table = "# chronos-results/1 experiment=t runs=1 revision=another\na,b\n1,2\n";
    bundle("runs-table", table, ONE).commit(&dir.0).unwrap();
    refused(&dir.0, "provenance line does not name the manifest's build");
}

#[test]
fn an_incomplete_command_writes_no_bundle_and_an_interrupted_one_is_reported() {
    let dir = scratch("incomplete");
    let half = Runs { expected: 2, ..ONE };
    assert!(bundle("runs-table", "x", half).commit(&dir.0).is_err());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    fs::create_dir(dir.0.join(".t-scenario-evidence.json.staging")).unwrap();
    let (found, unfinished) = manifests(&dir.0).unwrap();
    assert!(found.is_empty());
    assert!(unfinished[0].contains("an interrupted write left"));
    let out = dir.0.join("out");
    assert!(envelope(&dir.0.to_string_lossy(), &out.to_string_lossy(), None).is_err());
}

#[test]
fn exit_codes_tell_verified_failed_and_refused_apart() {
    let code = |args: &[&str]| {
        let run = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        run.status.code().unwrap()
    };
    let dir = copy("pass", "codes");
    let path = dir.0.to_string_lossy().to_string();
    let out = dir.0.join("out").to_string_lossy().to_string();
    assert_eq!(code(&["verify-evidence", &path, "release"]), 0);
    assert_eq!(code(&["envelope", &path, &out]), 0);
    fs::remove_file(
        dir.0
            .join("computemesh-worker-crash-r11-min-invariants.json"),
    )
    .unwrap();
    assert_eq!(code(&["verify-evidence", &path]), 1);
    assert_eq!(code(&["envelope", &path, &out]), 2);
    fs::write(manifest(&dir.0), "{}").unwrap();
    assert_eq!(code(&["verify-evidence", &path]), 2);
    assert_eq!(code(&["scenario", "a", "b"]), 2);
}

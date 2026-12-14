//! Parity with the Java program (ADR-0041): each ported command must print exactly the bytes of the golden
//! fixture the Java `verify` checks for the same arguments (line endings normalized, as `verify` does), and
//! print them again on a second run.

use std::path::PathBuf;
use std::process::Command;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/test/fixtures")
}

fn run(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .args(args)
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .output()
        .expect("the binary runs");
    assert!(
        output.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("UTF-8 output")
        .replace("\r\n", "\n")
}

fn check(args: &[&str], fixture: &str) {
    let expected = std::fs::read_to_string(fixtures().join(fixture))
        .expect("fixture")
        .replace("\r\n", "\n");
    let first = run(args);
    assert_eq!(expected, first, "{args:?} differs from {fixture}");
    assert_eq!(first, run(args), "{args:?} differs between runs");
}

#[test]
fn ordering() {
    check(&["ordering"], "ordering.trace");
}

#[test]
fn an_unported_command_is_refused_with_status_two() {
    let status = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .arg("no-such-demo")
        .status()
        .unwrap();
    assert_eq!(Some(2), status.code());
}

#[test]
fn flood_once_is_the_default_command() {
    check(&[], "flood-once.trace");
    check(&["flood"], "flood-once.trace");
}

#[test]
fn flood_seeded() {
    check(
        &["flood", "seed=42", "jitter=3", "loss=150"],
        "flood-seeded.trace",
    );
}

#[test]
fn invalid_flood_options_are_refused_with_the_java_message_and_status_two() {
    for (args, message) in [
        (&["flood", "seed"][..], "Expected key=value but got seed"),
        (
            &["flood", "loss=1001"],
            "Loss must be within 0..1000 per mille",
        ),
        (&["flood", "seed=x"], "For input string: \"x\""),
        (
            &["flood", "drift=3"],
            "The flood demo has no clocks to drift; drift=PER_MILLE is for the Raft demos and lab",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(stderr.contains("Usage: java -jar chronos.jar [flood]"));
        assert!(output.stdout.is_empty());
    }
}

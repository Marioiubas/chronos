//! ADR-0063 U1: the outputs both ComputeMesh lines gave before their models were merged, as SHA-256 sums. Every row
//! of `baseline/adr-0063.tsv` is one output of one command; the merged build must give the same bytes. A row that
//! fails means the merge changed something recorded: the row is not re-recorded.
//!
//! The file needs only the binary and the committed inputs, so it runs unchanged on either line. A row's line is
//! `this` (rc.3), `other` (rc.4 to rc.9) or `both`.

use chronos::digest::sha256::hex_digest;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const BASELINE: &str = include_str!("baseline/adr-0063.tsv");
/// How many rows each line has; a row may be added, never dropped.
const THIS: usize = 327;
const OTHER: usize = 318;
const BOTH: usize = 65;

struct Row {
    line: &'static str,
    status: i32,
    output: &'static str,
    sha256: &'static str,
    source: &'static str,
    command: &'static str,
}

fn rows() -> Vec<Row> {
    let mut lines = BASELINE.lines().filter(|l| !l.starts_with('#'));
    assert_eq!(
        Some("line\tstatus\toutput\tsha256\tsource\tcommand"),
        lines.next()
    );
    lines
        .map(|l| {
            let f: Vec<&'static str> = l.split('\t').collect();
            assert_eq!(6, f.len(), "a row has six fields: {l}");
            Row {
                line: f[0],
                status: f[1].parse().expect("a status"),
                output: f[2],
                sha256: f[3],
                source: f[4],
                command: f[5],
            }
        })
        .collect()
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The digest of a file; a `.csv` without its `#` lines, which name the build that wrote it.
fn digest(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if path.extension().is_some_and(|e| e == "csv") {
        let kept: Vec<u8> = bytes
            .split_inclusive(|b| *b == b'\n')
            .filter(|l| !l.starts_with(b"#"))
            .flatten()
            .copied()
            .collect();
        return Ok(hex_digest(&kept));
    }
    Ok(hex_digest(&bytes))
}

/// Runs one command into its own directory and lists what differs from its rows.
fn differences(command: &str, rows: &[&Row], directory: &Path) -> Vec<String> {
    let _ = std::fs::remove_dir_all(directory);
    std::fs::create_dir_all(directory).expect("an output directory");
    let out = directory.to_str().expect("a UTF-8 path");
    let run = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .args(command.split(' ').map(|a| if a == "OUT" { out } else { a }))
        .current_dir(root())
        .output()
        .expect("the binary runs");
    let mut found = Vec::new();
    for row in rows {
        if run.status.code() != Some(row.status) {
            found.push(format!(
                "{command}: status {:?}, not {}: {}",
                run.status.code(),
                row.status,
                String::from_utf8_lossy(&run.stderr).trim()
            ));
            continue;
        }
        match digest(&directory.join(row.output)) {
            Ok(d) if d == row.sha256 => {}
            Ok(d) => found.push(format!(
                "{command}: {} is {d}, not {}",
                row.output, row.sha256
            )),
            Err(e) => found.push(format!("{command}: {e}")),
        }
    }
    found
}

/// Checks every row of the given lines, each command once.
fn check(name: &str, lines: &[&str]) {
    let rows = rows();
    let mut commands: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in rows.iter().filter(|r| lines.contains(&r.line)) {
        commands.entry(row.command).or_default().push(row);
    }
    let commands: Vec<(&str, Vec<&Row>)> = commands.into_iter().collect();
    assert!(!commands.is_empty(), "no rows for {lines:?}");
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("baseline")
        .join(name);
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((command, rows)) = commands.get(i) else {
                    break;
                };
                let differs = differences(command, rows, &base.join(i.to_string()));
                found.lock().unwrap().extend(differs);
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort();
    assert!(
        found.is_empty(),
        "{} baseline outputs differ (ADR-0063 section 2):\n{}",
        found.len(),
        found.join("\n")
    );
}

/// The rows themselves: none lost, none twice, and each recorded file they reproduce still has the recorded bytes.
#[test]
fn the_baseline_is_whole_and_its_recorded_files_are_unchanged() {
    let rows = rows();
    let count = |line: &str| rows.iter().filter(|r| r.line == line).count();
    assert_eq!(
        (THIS, OTHER, BOTH),
        (count("this"), count("other"), count("both"))
    );
    let mut keys: Vec<_> = rows.iter().map(|r| (r.command, r.output)).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(rows.len(), keys.len(), "two rows for one output");
    for row in rows.iter().filter(|r| r.line != "other") {
        for source in row.source.split(';') {
            if source != "generated" && !source.starts_with("owner-mac:") {
                assert_eq!(Ok(row.sha256.to_string()), digest(&root().join(source)));
            }
        }
    }
}

#[test]
fn this_lines_outputs_are_unchanged() {
    check("this", &["this", "both"]);
}

#[test]
#[ignore = "needs the other line's model and files: ADR-0063 U2 enables it"]
fn the_other_lines_outputs_are_unchanged() {
    check("other", &["other", "both"]);
}

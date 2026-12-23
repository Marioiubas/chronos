//! An evidence bundle (`chronos-evidence/1`, ADR-0042): the files one command wrote, with a manifest that says what
//! experiment they are, what they contain, which build wrote them, and how to check them.
//!
//! The manifest keeps four kinds of fact apart:
//! - **identity**: the logical experiment, the plan's text and digest, each input's digest, and the resolved parameters.
//!   The same plan and inputs give the same identity on any build or machine.
//! - **results**: what the run produced, independent of the build: run counts, the invariant check, and each
//!   artifact's content digest (a table's rows below its provenance line, a chart's whole file).
//! - **build** and **files**: the build that wrote them (`build.rs`'s provenance) and each file's size and digest as
//!   written, provenance line included.
//! - **execution**: what only this execution knows, the executable's own digest; volatile, and covered by no digest.
//!
//! No clock, host name, user, absolute path, or environment variable is recorded.
//!
//! [`Bundle::commit`] writes transactionally. Every file goes first into a staging directory beside the destination.
//! Then the destination's old manifest is removed, the files are renamed into place, and the new manifest is renamed
//! last. A manifest therefore exists only beside a complete set of the files it lists: a write that stops part way
//! leaves files without a manifest, which `verify-evidence` reports as incomplete, never as a success.

use super::json::Json;
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::provenance::BuildProvenance;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The manifest's schema.
pub const SCHEMA: &str = "chronos-evidence/1";
/// The end of a manifest's file name.
pub const SUFFIX: &str = "-evidence.json";

/// A table file: the provenance line, then CSV. Its content digest covers the CSV alone.
pub const CSV_KINDS: [&str; 16] = [
    "runs-table",
    "summary-table",
    "timeline-table",
    "timeline-summary-table",
    "series-table",
    "axis-table",
    "replay-table",
    "replay-summary-table",
    "replayed-runs-table",
    // ADR-0049.
    "exploration-runs-table",
    "exploration-cells-table",
    // ADR-0066 P4.
    "exploration-coverage-table",
    "exploration-skipped-table",
    "minimize-steps-table",
    // ADR-0052.
    "differential-table",
    // ADR-0066 P6.
    CAMPAIGN_TABLE_KIND,
];
/// Every verdict of a campaign (ADR-0066 P6), one row each, and its report, a `chronos-campaign-report/1` file.
pub const CAMPAIGN_TABLE_KIND: &str = "campaign-table";
pub const CAMPAIGN_REPORT_KIND: &str = "campaign-report";
/// A chart file. Its content digest is the whole file's.
pub const PNG_KINDS: [&str; 2] = ["bar-chart", "line-chart"];
/// A `chronos-run/1` file with its trace (ADR-0046). Its content digest leaves out the provenance line and the seal,
/// the two lines that name the build, so that it is a result independent of the build as a table's rows are.
pub const RUN_FILE_KIND: &str = "run-file";
/// JSON files of a scenario bundle (ADR-0046): the trace as JSON lines, and the invariant report. Their content
/// digest is the whole file's.
pub const JSON_KINDS: [&str; 2] = ["trace-json-lines", "invariant-report"];

/// ADR-0052: a `chronos-prediction/1` file and a `chronos-differential/1` report, each named by its schema. Their
/// content digest is the whole file's.
pub const DIFFERENTIAL_KINDS: [(&str, &str); 2] = [
    ("prediction", "chronos-prediction/1"),
    ("differential-report", "chronos-differential/1"),
];

/// A `chronos-scenario/1` file (ADR-0049): a run `explore` found, or a scenario `minimize` wrote. Its content digest
/// is the whole file's.
pub const SCENARIO_FILE_KIND: &str = "scenario-file";

/// One file of a bundle.
#[derive(Debug, Clone)]
pub struct Artifact {
    /// Its name within the bundle's directory.
    pub path: String,
    pub kind: &'static str,
    pub content: Vec<u8>,
    /// What else describes it, deterministically: rows, size, what it was drawn from.
    pub facts: Vec<(String, Json)>,
}

impl Artifact {
    /// The digest of its content independent of the build: below the provenance line for a table, the file for a chart.
    pub fn result_digest(&self) -> String {
        sha256::hex_digest(&result_bytes(self.kind, &self.content))
    }
}

/// The bytes an artifact's result digest covers: [`body`], or for a run file every line but its provenance line and
/// its seal.
pub fn result_bytes<'a>(kind: &str, content: &'a [u8]) -> std::borrow::Cow<'a, [u8]> {
    if kind != RUN_FILE_KIND {
        return std::borrow::Cow::Borrowed(body(kind, content));
    }
    let lines: Vec<&[u8]> = content.split_inclusive(|b| *b == b'\n').collect();
    let last = lines.len().saturating_sub(1);
    let mut kept = Vec::with_capacity(content.len());
    for (i, line) in lines.iter().enumerate() {
        let provenance = i == 2 && line.starts_with(b"provenance ");
        let seal = i == last && line.starts_with(b"sha256 ");
        if !provenance && !seal {
            kept.extend_from_slice(line);
        }
    }
    std::borrow::Cow::Owned(kept)
}

/// The part of a file that is the result: a table without its first (provenance) line, or a chart as a whole.
pub fn body<'a>(kind: &str, content: &'a [u8]) -> &'a [u8] {
    if CSV_KINDS.contains(&kind) {
        match content.iter().position(|b| *b == b'\n') {
            Some(end) if content.starts_with(b"# ") => &content[end + 1..],
            _ => content,
        }
    } else {
        content
    }
}

/// How many runs the command set out to do and what became of them. A bundle is only written for a complete command,
/// so completed equals expected; the counts are there for tools that distribute runs and must check that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Runs {
    pub expected: usize,
    pub completed: usize,
    pub failed: usize,
    pub cancelled: usize,
}

/// Everything a manifest records, before it is written.
pub struct Bundle {
    /// The command that wrote it, as in the manifest's file name: `report`, `charts`, or `axis-check`.
    pub command: &'static str,
    pub experiment: String,
    pub identity: Json,
    pub runs: Runs,
    pub invariants: Json,
    pub rendering: Json,
    pub artifacts: Vec<Artifact>,
    pub build: BuildProvenance,
    /// The executable's SHA-256 as the program read it, or `unknown`.
    pub executable: String,
}

impl Bundle {
    /// The manifest's file name: `EXPERIMENT-COMMAND-evidence.json`.
    pub fn manifest_name(&self) -> String {
        format!("{}-{}{SUFFIX}", self.experiment, self.command)
    }

    /// The manifest as a JSON value.
    pub fn manifest(&self) -> Json {
        let identity_sha256 = sha256::hex_digest(self.identity.compact().as_bytes());
        let artifacts = self
            .artifacts
            .iter()
            .map(|artifact| {
                let mut fields = vec![
                    ("path".to_string(), Json::str(&artifact.path)),
                    ("kind".to_string(), Json::str(artifact.kind)),
                    ("sha256".to_string(), Json::str(artifact.result_digest())),
                ];
                fields.extend(artifact.facts.iter().cloned());
                Json::Object(fields)
            })
            .collect();
        let results = Json::object([
            (
                "runs",
                Json::object([
                    ("expected", Json::int(self.runs.expected as u64)),
                    ("completed", Json::int(self.runs.completed as u64)),
                    ("failed", Json::int(self.runs.failed as u64)),
                    ("cancelled", Json::int(self.runs.cancelled as u64)),
                ]),
            ),
            ("invariants", self.invariants.clone()),
            ("rendering", self.rendering.clone()),
            ("artifacts", Json::Array(artifacts)),
        ]);
        let results_sha256 = sha256::hex_digest(results.compact().as_bytes());
        let files = self
            .artifacts
            .iter()
            .map(|artifact| {
                Json::object([
                    ("path", Json::str(&artifact.path)),
                    ("bytes", Json::int(artifact.content.len() as u64)),
                    ("sha256", Json::str(sha256::hex_digest(&artifact.content))),
                ])
            })
            .collect();
        let build = build_json(&self.build);
        let execution_sha256 = sha256::hex_digest(
            format!(
                "{identity_sha256}\n{}\n{}\n{}\n",
                build.compact(),
                results_sha256,
                self.executable
            )
            .as_bytes(),
        );
        Json::object([
            ("schema", Json::str(SCHEMA)),
            ("command", Json::str(self.command)),
            ("experiment", Json::str(&self.experiment)),
            ("identity", self.identity.clone()),
            ("identity_sha256", Json::str(identity_sha256)),
            ("results", results),
            ("results_sha256", Json::str(results_sha256)),
            ("build", build),
            ("files", Json::Array(files)),
            (
                "execution",
                Json::object([
                    ("executable_sha256", Json::str(&self.executable)),
                    ("execution_sha256", Json::str(execution_sha256)),
                    (
                        "note",
                        Json::str(
                            "Volatile and self-reported: the program hashed its own file. Release evidence binds the \
                             executable's digest outside the program.",
                        ),
                    ),
                ]),
            ),
        ])
    }

    /// Writes every file and then the manifest into `directory`, transactionally (see the module documentation), and
    /// returns the manifest's path. Refuses a bundle whose runs are not all complete, or that names a file twice.
    pub fn commit(&self, directory: &Path) -> Result<PathBuf> {
        let runs = self.runs;
        if runs.completed != runs.expected || runs.failed != 0 || runs.cancelled != 0 {
            return Err(Error::State(format!(
                "Only a complete command writes evidence: {} of {} runs completed, {} failed, {} cancelled",
                runs.completed, runs.expected, runs.failed, runs.cancelled
            )));
        }
        let name = self.manifest_name();
        let mut names: Vec<&str> = self.artifacts.iter().map(|a| a.path.as_str()).collect();
        names.push(&name);
        names.sort_unstable();
        if names.windows(2).any(|pair| pair[0] == pair[1])
            || names
                .iter()
                .any(|n| n.is_empty() || n.contains(['/', '\\']) || n.starts_with('.'))
        {
            return Err(Error::State(
                "Every file of a bundle needs its own plain name".into(),
            ));
        }
        let manifest = self.manifest().pretty();
        let failed = |what: &str, path: &Path, error: std::io::Error| {
            Error::Failed(format!("Cannot {what} {}: {error}", path.display()))
        };
        fs::create_dir_all(directory).map_err(|e| failed("create", directory, e))?;
        let staging = directory.join(format!(".{name}.staging"));
        if staging.exists() {
            // What an interrupted write of this same bundle left; it never held a published manifest.
            fs::remove_dir_all(&staging).map_err(|e| failed("clear", &staging, e))?;
        }
        fs::create_dir(&staging).map_err(|e| failed("create", &staging, e))?;
        for artifact in &self.artifacts {
            write_synced(&staging.join(&artifact.path), &artifact.content)?;
        }
        write_synced(&staging.join(&name), manifest.as_bytes())?;
        let published = directory.join(&name);
        match fs::remove_file(&published) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(failed("remove the old manifest", &published, error)),
        }
        for artifact in &self.artifacts {
            let target = directory.join(&artifact.path);
            fs::rename(staging.join(&artifact.path), &target)
                .map_err(|e| failed("move into place", &target, e))?;
        }
        fs::rename(staging.join(&name), &published)
            .map_err(|e| failed("publish", &published, e))?;
        sync_directory(directory);
        fs::remove_dir(&staging).map_err(|e| failed("remove", &staging, e))?;
        Ok(published)
    }
}

/// The build's provenance as recorded in a manifest.
pub fn build_json(build: &BuildProvenance) -> Json {
    Json::Object(
        build
            .fields()
            .into_iter()
            .map(|(name, value)| (name.to_string(), Json::str(value)))
            .collect(),
    )
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<()> {
    let fail =
        |error: std::io::Error| Error::Failed(format!("Cannot write {}: {error}", path.display()));
    let mut file = fs::File::create(path).map_err(fail)?;
    file.write_all(bytes).map_err(fail)?;
    file.sync_all().map_err(fail)
}

/// Makes the renames durable where the platform allows syncing a directory; elsewhere the renames stand as they are.
fn sync_directory(directory: &Path) {
    if let Ok(handle) = fs::File::open(directory) {
        let _ = handle.sync_all();
    }
}

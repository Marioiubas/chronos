//! `corpus-check FILE|DIR` (ADR-0066 P5): the regression corpus. An entry records one confirmed finding: the model
//! versions that have it and do not, its scenario, and the real runs that showed it. The command checks the entry's
//! files against their digests, then runs the scenario on both versions. It tests Chronos's models, not the system
//! the finding is about.

use super::files;
use super::scenario_run;
use super::strict::{Reader, NOT_RECORDED};
use crate::error::{Error, Result};
use crate::evidence::Json;
use crate::provenance::BuildProvenance;
use crate::scenario::report::INVARIANT;
use crate::target;
use std::fs;
use std::path::{Path, PathBuf};

pub const SCHEMA: &str = "chronos-corpus/1";
/// The same, except that a commit's name may also have 64 digits: a repository that uses SHA-256 (ADR-0074).
pub const SCHEMA_2: &str = "chronos-corpus/2";
/// What an entry gives as `fixed` when no version has a fix.
pub const NOT_FIXED: &str = "not fixed";

const KEYS: [&str; 11] = [
    "schema",
    "finding",
    "title",
    "kind",
    "scenario",
    "affected",
    "fixed",
    "real_runs",
    "upstream_tests",
    "records",
    "limitations",
];
const RUN_KEYS: [&str; 13] = [
    "version",
    "revision",
    "check",
    "result",
    "runs",
    "evidence_class",
    "host",
    "binary_sha256",
    "archive_sha256",
    "harness_revision",
    "scenario_sha256",
    "observations_sha256",
    "file",
];

/// A model version of an entry, and the check that decides there.
struct Version {
    model: String,
    check: String,
}

struct Entry {
    finding: String,
    file: PathBuf,
    scenario: PathBuf,
    text: String,
    affected: Version,
    fixed: Option<Version>,
    files: usize,
    not_recorded: usize,
}

/// What `corpus-check` printed, and its exit status: 0 when every entry behaves as it says, 1 when one does not.
pub struct Checked {
    pub lines: Vec<String>,
    pub status: i32,
}

/// What only an entry holds.
impl Reader<'_> {
    /// A model version, whose revision must be the one the model was read from.
    fn version(&mut self, json: &Json, place: &str, sha256: bool) -> Result<Version> {
        self.object(json, place, &["model", "revision", "fix_commit", "check"])?;
        let model = self.known(json, place, "model")?;
        let revision = self.known(json, place, "revision")?;
        self.commit(&revision, &format!("revision in {place}"), sha256)?;
        let fix = self.text(json, place, "fix_commit")?;
        if fix != "none" {
            self.commit(&fix, &format!("fix_commit in {place}"), sha256)?;
        }
        let source = target::ALL
            .of_model(&model)
            .and_then(|t| t.source(&model))
            .unwrap_or("");
        if !source.contains(&format!("@{revision} ")) {
            return self.refuse(format!(
                "{place}: the model {model} was not read from the revision {revision} but from \"{source}\""
            ));
        }
        let check = self.known(json, place, "check")?;
        Ok(Version { model, check })
    }

    fn real_run(&mut self, json: &Json, place: &str, sha256: bool) -> Result<()> {
        self.object(json, place, &RUN_KEYS)?;
        for key in ["version", "check", "evidence_class", "host"] {
            self.text(json, place, key)?;
        }
        for key in ["revision", "harness_revision"] {
            let text = self.text(json, place, key)?;
            self.commit(&text, &format!("{key} in {place}"), sha256)?;
        }
        for key in ["binary_sha256", "archive_sha256", "scenario_sha256"] {
            let text = self.text(json, place, key)?;
            self.hex(&text, &format!("{key} in {place}"), 64)?;
        }
        let result = self.known(json, place, "result")?;
        if !["pass", "fail"].contains(&result.as_str()) {
            return self.refuse(format!("result in {place} is neither pass nor fail"));
        }
        let runs = match json.get("runs") {
            Some(Json::Int(n)) if *n > 0 => Some(*n),
            Some(Json::Str(text)) if text == NOT_RECORDED => {
                self.not_recorded += 1;
                None
            }
            _ => return self.refuse(format!("runs in {place} is not a number of runs")),
        };
        // Either the observations are listed, or a committed file lists them.
        match (json.get("file"), json.get("observations_sha256")) {
            (Some(Json::Str(none)), _) if none == "not committed" => {
                if let Some(digests) = self.list(json, "observations_sha256")? {
                    if Some(digests.len() as i128) != runs {
                        return self.refuse(format!("{place} does not have one of observations_sha256 per run"));
                    }
                    for digest in digests {
                        let text = digest.as_str().unwrap_or("");
                        self.hex(text, &format!("observations_sha256 in {place}"), 64)?;
                    }
                }
            }
            (Some(file), Some(Json::Str(inside))) if inside == "in file" => {
                self.pinned(file, &format!("file in {place}"))?;
            }
            _ => {
                return self.refuse(format!(
                    "{place} gives either a file and observations_sha256 \"in file\", or file \"not committed\" and the digests"
                ))
            }
        }
        Ok(())
    }
}

fn parse(file: &Path) -> Result<Entry> {
    let json = Json::parse(&files::read_text("corpus", &file.to_string_lossy())?)?;
    let mut r = Reader {
        file,
        what: "entry",
        files: 0,
        not_recorded: 0,
    };
    let sha256 = match json.get("schema").and_then(Json::as_str) {
        Some(SCHEMA) => false,
        Some(SCHEMA_2) => true,
        _ => return r.refuse(format!("schema is neither {SCHEMA} nor {SCHEMA_2}")),
    };
    let place = "the entry";
    r.object(&json, place, &KEYS)?;
    let finding = r.known(&json, place, "finding")?;
    if file.file_stem().and_then(|s| s.to_str()) != Some(&finding) {
        return r.refuse(format!(
            "the finding is {finding}, which is not the file's name"
        ));
    }
    r.known(&json, place, "title")?;
    if !matches!(json.get("kind").and_then(Json::as_int), Some(1..=4)) {
        return r.refuse("kind is not 1 to 4 (ADR-0052 §7)");
    }
    let scenario = r.pinned(json.get("scenario").unwrap(), "scenario")?;
    let affected = r.version(json.get("affected").unwrap(), "affected", sha256)?;
    let fixed = match json.get("fixed").unwrap() {
        Json::Str(text) if text == NOT_FIXED => None,
        version => Some(r.version(version, "fixed", sha256)?),
    };
    for (i, run) in r
        .list(&json, "real_runs")?
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        r.real_run(run, &format!("real_runs[{i}]"), sha256)?;
    }
    for (i, test) in r
        .list(&json, "upstream_tests")?
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        let place = format!("upstream_tests[{i}]");
        r.object(test, &place, &["revision", "file", "test"])?;
        let revision = r.known(test, &place, "revision")?;
        r.commit(&revision, &format!("revision in {place}"), sha256)?;
        r.known(test, &place, "file")?;
        r.known(test, &place, "test")?;
    }
    for key in ["records", "limitations"] {
        for item in r.list(&json, key)?.unwrap_or(&[]) {
            match item.as_str() {
                Some(name) if key == "records" => {
                    r.beside(name)?;
                }
                Some(text) if !text.trim().is_empty() => {}
                _ => return r.refuse(format!("{key} holds something that is not a text")),
            }
        }
    }
    Ok(Entry {
        finding,
        file: file.to_path_buf(),
        text: files::read_text("scenario", &scenario.to_string_lossy())?,
        scenario,
        affected,
        fixed,
        files: r.files,
        not_recorded: r.not_recorded,
    })
}

/// What came of a scenario on one version.
struct Ran {
    /// The invariants that failed, or all checks that did if the version did not promise its own.
    failed: Vec<String>,
    status: String,
    promised: bool,
}

/// Runs the entry's scenario with `version` as its model and nothing else changed.
fn run(entry: &Entry, version: &Version, build: &BuildProvenance) -> Result<Ran> {
    let mut json = Json::parse(&entry.text)?;
    if let Json::Object(fields) = &mut json {
        for (_, value) in fields.iter_mut().filter(|(key, _)| key == "model") {
            *value = Json::str(&version.model);
        }
    }
    let opened = scenario_run::open_text(&entry.scenario.to_string_lossy(), json.pretty())?;
    let report = opened
        .scenario
        .run(&super::run_file::Provenance::of_build(build))?
        .report;
    let Some(check) = report.checks.iter().find(|c| c.id == version.check) else {
        return Err(Error::Argument(format!(
            "{}: the model {} has no check {}",
            entry.file.display(),
            version.model,
            version.check
        )));
    };
    // A version may not have promised yet what a later one repaired. Its check is a hypothesis then, and all checks count.
    let promised = check.kind == INVARIANT;
    let failed = report
        .checks
        .iter()
        .filter(|c| (c.kind == INVARIANT || !promised) && c.status() == "fail")
        .map(|c| c.id.to_string())
        .collect();
    Ok(Ran {
        failed,
        status: check.status().to_string(),
        promised,
    })
}

/// The entries a path names: one file, or every `.json` file of a directory in the order of their names.
fn entries(path: &Path) -> Result<Vec<PathBuf>> {
    if !path.is_dir() {
        return Ok(vec![path.to_path_buf()]);
    }
    let cannot = |e| Error::Argument(format!("Cannot read {}: {e}", path.display()));
    let mut found = Vec::new();
    for item in fs::read_dir(path).map_err(cannot)? {
        let item = item.map_err(cannot)?.path();
        if item.extension().is_some_and(|e| e == "json") {
            found.push(item);
        }
    }
    found.sort();
    if found.is_empty() {
        return Err(Error::Argument(format!(
            "{} has no entries",
            path.display()
        )));
    }
    Ok(found)
}

/// `corpus-check FILE|DIR`: every entry is read and its files are checked before any scenario runs.
pub fn corpus_check(path: &str, build: &BuildProvenance) -> Result<Checked> {
    let entries: Vec<Entry> = entries(Path::new(path))?
        .iter()
        .map(|file| parse(file))
        .collect::<Result<_>>()?;
    let mut lines = Vec::new();
    let mut met = 0;
    for entry in &entries {
        let mut holds = true;
        let mut say = |version: &Version, wanted: &str, ran: Ran| {
            let Ran {
                failed,
                status,
                promised,
            } = ran;
            // The affected version fails its check and no other that counts; the fixed one exercises its check and fails none.
            let ok = status == wanted
                && match wanted {
                    "fail" => failed == [version.check.clone()],
                    _ => failed.is_empty(),
                };
            holds &= ok;
            let failed = match failed.as_slice() {
                [] => "none".to_string(),
                some => some.join(" "),
            };
            lines.push(format!(
                "{} {} on {}: {} expected {wanted}, found {status}; failing {}: {failed}",
                if ok { "met" } else { "NOT MET" },
                entry.finding,
                version.model,
                version.check,
                match promised {
                    true => "invariants",
                    false => "checks, promised by this version or not",
                },
            ));
        };
        say(&entry.affected, "fail", run(entry, &entry.affected, build)?);
        match &entry.fixed {
            Some(version) => {
                say(version, "pass", run(entry, version, build)?);
            }
            None => lines.push(format!(
                "# {}: no version has a fix, so only the failure is checked",
                entry.finding
            )),
        }
        met += usize::from(holds);
        lines.push(format!(
            "# {}: files with the digest given: {}; facts not recorded: {}",
            entry.finding, entry.files, entry.not_recorded
        ));
    }
    lines.push(format!(
        "# corpus: {met} of {} entries behave as recorded; a test of Chronos's models, not of the systems they describe",
        entries.len()
    ));
    Ok(Checked {
        lines,
        status: i32::from(met != entries.len()),
    })
}

#[cfg(test)]
#[path = "corpus_run_tests.rs"]
mod tests;

//! Checking an evidence bundle (ADR-0042): the manifest is well formed, its digests recompute, every file it lists is
//! there with the size and digest it records, every table carries the provenance line of the build the manifest names,
//! every chart decodes to the size it records, and every run completed. With `release`, the build must also be known,
//! committed, and clean.
//!
//! What this establishes is narrow: the files are the ones the manifest describes, and the manifest is consistent.
//! It does not establish that the program that wrote them is correct, or who ran it: nothing here is a signature.

use super::bundle::{
    result_bytes, CAMPAIGN_REPORT_KIND, CSV_KINDS, DIFFERENTIAL_KINDS, JSON_KINDS, PNG_KINDS,
    RUN_FILE_KIND, SCENARIO_FILE_KIND, SCHEMA, SUFFIX,
};
use super::json::Json;
use crate::chart::png;
use crate::differential::campaign;
use crate::digest::sha256;
use crate::error::{Error, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// The outcome for one manifest: what was checked and every problem found (none when it verifies).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub manifest: PathBuf,
    pub files: usize,
    pub identity: String,
    pub results: String,
    pub problems: Vec<String>,
}

/// The manifests a path names: the file itself, or every `*-evidence.json` in a directory, in name order. A directory
/// with none, or with a staging directory an interrupted write left, is reported, not passed.
pub fn manifests(path: &Path) -> Result<(Vec<PathBuf>, Vec<String>)> {
    if path.is_file() {
        return Ok((vec![path.to_path_buf()], Vec::new()));
    }
    let listing = fs::read_dir(path)
        .map_err(|e| Error::Argument(format!("Cannot read {}: {e}", path.display())))?;
    let mut found = Vec::new();
    let mut unfinished = Vec::new();
    for entry in listing {
        let entry =
            entry.map_err(|e| Error::Argument(format!("Cannot read {}: {e}", path.display())))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(SUFFIX) && !name.starts_with('.') {
            found.push(entry.path());
        } else if name.starts_with('.') && name.ends_with(".staging") {
            unfinished.push(format!(
                "an interrupted write left {name}: its files were never published"
            ));
        }
    }
    found.sort();
    unfinished.sort();
    if found.is_empty() {
        unfinished.push(format!(
            "no evidence manifest in {}: the output is incomplete or not a bundle",
            path.display()
        ));
    }
    Ok((found, unfinished))
}

/// Checks one manifest and the files beside it. A manifest that cannot be read or parsed is an `Err` (refused); every
/// other failure is a problem in the verdict.
pub fn verify(manifest: &Path, release: bool) -> Result<Verdict> {
    let text = fs::read_to_string(manifest)
        .map_err(|e| Error::Argument(format!("Cannot read {}: {e}", manifest.display())))?;
    let json = Json::parse(&text).map_err(|e| {
        Error::Argument(format!(
            "{} is not an evidence manifest: {e}",
            manifest.display()
        ))
    })?;
    let directory = manifest.parent().unwrap_or(Path::new("."));
    let mut problems = Vec::new();
    let field = |value: &Json, key: &str| -> Result<Json> {
        value
            .get(key)
            .cloned()
            .ok_or_else(|| Error::Argument(format!("{} lacks the field {key}", manifest.display())))
    };
    let text_of = |value: &Json, key: &str| -> Result<String> {
        field(value, key)?
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| {
                Error::Argument(format!(
                    "{} has a {key} that is not text",
                    manifest.display()
                ))
            })
    };
    let schema = text_of(&json, "schema")?;
    if schema != SCHEMA {
        return Err(Error::Argument(format!(
            "{} is {schema}, not {SCHEMA}",
            manifest.display()
        )));
    }
    let identity = field(&json, "identity")?;
    let results = field(&json, "results")?;
    let build = field(&json, "build")?;
    let files = field(&json, "files")?;
    field(&json, "execution")?;
    let identity_sha256 = text_of(&json, "identity_sha256")?;
    let results_sha256 = text_of(&json, "results_sha256")?;
    let experiment = text_of(&json, "experiment")?;
    let command = text_of(&json, "command")?;
    let expected_name = format!("{experiment}-{command}{SUFFIX}");
    if manifest
        .file_name()
        .is_some_and(|name| name.to_string_lossy() != expected_name)
    {
        problems.push(format!(
            "the manifest's file name should be {expected_name}"
        ));
    }
    if sha256::hex_digest(identity.compact().as_bytes()) != identity_sha256 {
        problems.push("the identity does not match identity_sha256".into());
    }
    if sha256::hex_digest(results.compact().as_bytes()) != results_sha256 {
        problems.push("the results do not match results_sha256".into());
    }
    if let Some(plan) = identity.get("plan") {
        let plan_text = text_of(plan, "text")?;
        if sha256::hex_digest(plan_text.as_bytes()) != text_of(plan, "sha256")? {
            problems.push("the plan's text does not match its digest".into());
        }
    }
    // ADR-0046: a scenario bundle records the scenario file it ran.
    if let Some(scenario) = identity.get("scenario_file") {
        let scenario_text = text_of(scenario, "text")?;
        if sha256::hex_digest(scenario_text.as_bytes()) != text_of(scenario, "sha256")? {
            problems.push("the scenario file's text does not match its digest".into());
        }
    }
    // Every run that was expected completed.
    let runs = field(&results, "runs")?;
    let count = |key: &str| field(&runs, key).map(|v| v.as_int());
    match (
        count("expected")?,
        count("completed")?,
        count("failed")?,
        count("cancelled")?,
    ) {
        (Some(expected), Some(completed), Some(0), Some(0)) if expected == completed => {}
        _ => problems.push("not every expected run completed".into()),
    }
    // Each file as written.
    let mut listed = Vec::new();
    let Some(files) = files.as_array() else {
        return Err(Error::Argument(format!(
            "{} has files that are not a list",
            manifest.display()
        )));
    };
    let mut contents = std::collections::BTreeMap::new();
    for entry in files {
        let path = text_of(entry, "path")?;
        if path.is_empty()
            || path.contains(['/', '\\'])
            || path.starts_with('.')
            || listed.contains(&path)
        {
            problems.push(format!(
                "the file name {path:?} is not a plain, unique name"
            ));
            continue;
        }
        listed.push(path.clone());
        let bytes = field(entry, "bytes")?.as_int();
        let digest = text_of(entry, "sha256")?;
        match fs::read(directory.join(&path)) {
            Err(error) => problems.push(format!("{path} cannot be read: {error}")),
            Ok(content) => {
                if Some(content.len() as i128) != bytes {
                    problems.push(format!(
                        "{path} has {} bytes, not the {bytes:?} recorded",
                        content.len()
                    ));
                }
                if sha256::hex_digest(&content) != digest {
                    problems.push(format!("{path} differs from its recorded digest"));
                }
                contents.insert(path, content);
            }
        }
    }
    // Each artifact's content, kind by kind.
    let completed = field(&runs, "completed")?.as_int().unwrap_or(-1);
    let suffix = provenance_suffix(&build).ok_or_else(|| {
        Error::Argument(format!("{} has an incomplete build", manifest.display()))
    })?;
    let provenance =
        format!("# chronos-results/1 experiment={experiment} runs={completed} {suffix}");
    let Some(artifacts) = field(&results, "artifacts")?
        .as_array()
        .map(<[Json]>::to_vec)
    else {
        return Err(Error::Argument(format!(
            "{} has artifacts that are not a list",
            manifest.display()
        )));
    };
    if artifacts.len() != listed.len() {
        problems.push(format!(
            "{} artifacts but {} files are listed",
            artifacts.len(),
            listed.len()
        ));
    }
    for artifact in &artifacts {
        let path = text_of(artifact, "path")?;
        let kind = text_of(artifact, "kind")?;
        let Some(content) = contents.get(&path) else {
            if !listed.contains(&path) {
                problems.push(format!("the artifact {path} is not among the files"));
            }
            continue;
        };
        if sha256::hex_digest(&result_bytes(&kind, content)) != text_of(artifact, "sha256")? {
            problems.push(format!("{path}'s content differs from its recorded result"));
        }
        if CSV_KINDS.contains(&kind.as_str()) {
            let text = String::from_utf8_lossy(content);
            let first = text.lines().next().unwrap_or_default();
            let rows = text.lines().count().saturating_sub(2) as i128;
            if field(artifact, "rows")?.as_int() != Some(rows) {
                problems.push(format!("{path} has {rows} rows, not the number recorded"));
            }
            if first != provenance {
                problems.push(format!(
                    "{path}'s provenance line does not name the manifest's build"
                ));
            }
        } else if PNG_KINDS.contains(&kind.as_str()) {
            match png::decode(content) {
                Err(error) => problems.push(format!("{path}: {error}")),
                Ok(image) => {
                    let width = field(artifact, "width")?.as_int();
                    let height = field(artifact, "height")?.as_int();
                    if width != Some(image.width.into()) || height != Some(image.height.into()) {
                        problems.push(format!(
                            "{path} is {}x{}, not the size recorded",
                            image.width, image.height
                        ));
                    }
                }
            }
        } else if kind == RUN_FILE_KIND {
            problems.extend(run_file_problems(&path, content, &build));
        } else if JSON_KINDS.contains(&kind.as_str()) {
            problems.extend(json_problems(&path, &kind, content, artifact, &results));
        } else if let Some((_, schema)) = DIFFERENTIAL_KINDS.iter().find(|(k, _)| *k == kind) {
            problems.extend(differential_problems(&path, schema, content, &results));
        } else if kind == CAMPAIGN_REPORT_KIND {
            problems.extend(campaign_problems(&path, content, (&identity, &results)));
        } else if kind == SCENARIO_FILE_KIND {
            // ADR-0049: a saved scenario must still read as one.
            let text = String::from_utf8_lossy(content);
            if let Err(error) = crate::target::ALL
                .of_scenario(&text)
                .and_then(|t| t.check(&text))
            {
                problems.push(format!("{path} is not a scenario file: {error}"));
            }
        } else {
            problems.push(format!("{path} is of an unknown kind {kind}"));
        }
    }
    if release {
        problems.extend(release_problems(&build, &json)?);
    }
    Ok(Verdict {
        manifest: manifest.to_path_buf(),
        files: listed.len(),
        identity: identity_sha256,
        results: results_sha256,
        problems,
    })
}

/// Why a bundle is not release evidence: an unknown or uncommitted build, an unknown executable digest, or table
/// provenance lines that do not carry the build's fields.
fn release_problems(build: &Json, manifest: &Json) -> Result<Vec<String>> {
    let get = |key: &str| {
        build
            .get(key)
            .and_then(Json::as_str)
            .unwrap_or("unknown")
            .to_string()
    };
    let mut problems = Vec::new();
    let revision = get("revision");
    if !(revision.len() == 40 && revision.bytes().all(|b| b.is_ascii_hexdigit())) {
        problems.push(format!(
            "release evidence needs a known revision, not {revision}"
        ));
    }
    if get("tree") != "clean" {
        problems.push(format!(
            "release evidence needs a clean tree, not {}",
            get("tree")
        ));
    }
    if !sha256::is_hex_digest(&get("sources")) {
        problems.push("release evidence needs a source digest".into());
    }
    for (name, value) in match build {
        Json::Object(fields) => fields.clone(),
        _ => Vec::new(),
    } {
        if value.as_str() == Some("unknown") && !matches!(name.as_str(), "revision" | "tree") {
            problems.push(format!("release evidence needs the build's {name}"));
        }
    }
    let executable = manifest
        .get("execution")
        .and_then(|e| e.get("executable_sha256"))
        .and_then(Json::as_str)
        .unwrap_or("unknown");
    if !sha256::is_hex_digest(executable) {
        problems.push(
            "release evidence needs the executable's digest (and binds it outside the program)"
                .into(),
        );
    }
    Ok(problems)
}

/// The suffix every table provenance line ends with for this build: `revision=R tree=T sources=S rust=V`.
pub fn provenance_suffix(build: &Json) -> Option<String> {
    let get = |key: &str| build.get(key).and_then(Json::as_str);
    Some(format!(
        "revision={} tree={} sources={} rust={}",
        get("revision")?,
        get("tree")?,
        get("sources")?,
        get("rustc_release")?
    ))
}

/// ADR-0046: a run file's seal holds and its provenance line names the manifest's build.
fn run_file_problems(path: &str, content: &[u8], build: &Json) -> Vec<String> {
    let mut problems = Vec::new();
    let text = String::from_utf8_lossy(content);
    let lines: Vec<&str> = text.lines().collect();
    if lines.first() != Some(&"# chronos-run/1") {
        problems.push(format!("{path} is not a chronos-run/1 file"));
        return problems;
    }
    let sealed = text
        .rfind("sha256 ")
        .filter(|&at| at == 0 || text.as_bytes()[at - 1] == b'\n')
        .map(|at| (&text[..at], text[at + "sha256 ".len()..].trim_end()));
    match sealed {
        Some((body, seal))
            if sha256::hex_digest(body.as_bytes()) == seal && text.ends_with('\n') => {}
        _ => problems.push(format!("{path}'s seal does not match its lines")),
    }
    let get = |key: &str| build.get(key).and_then(Json::as_str).unwrap_or("unknown");
    let expected = format!(
        "provenance revision={} source={} java=rust-{}",
        get("revision"),
        get("sources"),
        get("rustc_release")
    );
    if lines.get(2) != Some(&expected.as_str()) {
        problems.push(format!(
            "{path}'s provenance line does not name the manifest's build"
        ));
    }
    problems
}

/// ADR-0046: the trace as JSON lines parses line by line with a header that counts its events, and the invariant
/// report parses with a verdict that agrees with its violations, its artifact entry, and the manifest's results.
fn json_problems(
    path: &str,
    kind: &str,
    content: &[u8],
    artifact: &Json,
    results: &Json,
) -> Vec<String> {
    let mut problems = Vec::new();
    let Ok(text) = std::str::from_utf8(content) else {
        return vec![format!("{path} is not UTF-8")];
    };
    if kind == "trace-json-lines" {
        let mut events = 0i128;
        for (i, line) in text.lines().enumerate() {
            let Ok(value) = Json::parse(line) else {
                problems.push(format!("{path} line {} is not JSON", i + 1));
                return problems;
            };
            if i == 0 {
                if value.get("schema").and_then(Json::as_str) != Some("chronos-trace-json/1") {
                    problems.push(format!(
                        "{path} does not start with a chronos-trace-json/1 header"
                    ));
                    return problems;
                }
                events = value.get("events").and_then(Json::as_int).unwrap_or(-1);
            } else if value.get("seq").and_then(Json::as_int) != Some(i as i128 - 1) {
                problems.push(format!("{path} line {} is out of sequence", i + 1));
                return problems;
            }
        }
        let lines = text.lines().count() as i128 - 1;
        if events != lines || artifact.get("events").and_then(Json::as_int) != Some(lines) {
            problems.push(format!(
                "{path} holds {lines} events, not the number recorded"
            ));
        }
        return problems;
    }
    let Ok(report) = Json::parse(text) else {
        return vec![format!("{path} is not JSON")];
    };
    if report.get("schema").and_then(Json::as_str) != Some("chronos-invariants/1") {
        return vec![format!("{path} is not a chronos-invariants/1 report")];
    }
    let violations: usize = report
        .get("checks")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        // ADR-0047: a hypothesis's violations are reported but do not decide the verdict.
        .filter(|check| check.get("kind").and_then(Json::as_str) != Some("hypothesis"))
        .map(|check| {
            check
                .get("violations")
                .and_then(Json::as_array)
                .map_or(0, <[Json]>::len)
        })
        .sum();
    let verdict = report.get("verdict").and_then(Json::as_str).unwrap_or("");
    let expected = if violations == 0 { "pass" } else { "fail" };
    if verdict != expected {
        problems.push(format!(
            "{path} says {verdict:?} with {violations} violations"
        ));
    }
    if artifact.get("verdict").and_then(Json::as_str) != Some(verdict)
        || results
            .get("invariants")
            .and_then(|i| i.get("verdict"))
            .and_then(Json::as_str)
            != Some(verdict)
    {
        problems.push(format!("{path}'s verdict differs from the manifest's"));
    }
    problems
}

/// ADR-0052: a prediction reads back strictly; a differential report names its schema and agrees with the manifest
/// on its discrepancies.
/// ADR-0066 P6: a campaign's status must follow from its gaps and discrepancies, and be the manifest's.
/// What a report repeats of its campaign file has to be there (ADR-0074): the manifest holds the file's text.
fn campaign_problems(
    path: &str,
    content: &[u8],
    (identity, results): (&Json, &Json),
) -> Vec<String> {
    let report = std::str::from_utf8(content).ok().map(Json::parse);
    let Some(Ok(report)) = report else {
        return vec![format!("{path} is not JSON")];
    };
    let mut problems = Vec::new();
    let text = |key: &str| report.get(key).and_then(Json::as_str);
    let stated = identity.get("campaign_file").and_then(|f| f.get("text"));
    let stated = stated
        .and_then(Json::as_str)
        .and_then(|t| Json::parse(t).ok());
    let stated = stated.as_ref().and_then(|c| c.get("not_seen"));
    let schema = match stated {
        Some(_) => campaign::REPORT_2,
        None => campaign::REPORT,
    };
    if text("schema") != Some(schema) {
        problems.push(format!("{path} is not a {schema} report"));
    }
    // The report adds its numbers after the fields of each item.
    let same = |a: &Json, b: &Json| match (a, b) {
        (Json::Object(stated), Json::Object(told)) => {
            told.len() == stated.len() + 3 && told.starts_with(stated)
        }
        _ => false,
    };
    let list = |json: Option<&Json>| json.and_then(Json::as_array).unwrap_or(&[]).to_vec();
    let (stated, told) = (list(stated), list(report.get("not_seen")));
    if stated.len() != told.len() || !stated.iter().zip(&told).all(|(a, b)| same(a, b)) {
        problems.push(format!(
            "{path} does not repeat what its campaign file says nobody can see"
        ));
    }
    if text("accepts") != Some(campaign::NOTHING) {
        problems.push(format!("{path} does not say that it accepts nothing"));
    }
    let gaps = report.get("gaps").and_then(Json::as_array);
    let discrepancies = report.get("discrepancies").and_then(Json::as_int);
    let (Some(gaps), Some(discrepancies)) = (gaps, discrepancies) else {
        problems.push(format!("{path} has no gaps or discrepancies"));
        return problems;
    };
    let status = campaign::status(gaps.len(), discrepancies as usize);
    let recorded = results.get("invariants").and_then(|i| i.get("status"));
    if text("status") != Some(status) || recorded.and_then(Json::as_str) != Some(status) {
        problems.push(format!(
            "{path}'s status should be {status}, from its gaps and discrepancies"
        ));
    }
    problems
}

fn differential_problems(path: &str, schema: &str, content: &[u8], results: &Json) -> Vec<String> {
    let Ok(text) = std::str::from_utf8(content) else {
        return vec![format!("{path} is not UTF-8")];
    };
    if schema == crate::differential::PREDICTION {
        return match crate::differential::Prediction::parse(text) {
            Ok(_) => Vec::new(),
            Err(error) => vec![format!("{path} is not a valid prediction: {error}")],
        };
    }
    let Ok(report) = Json::parse(text) else {
        return vec![format!("{path} is not JSON")];
    };
    let mut problems = Vec::new();
    // E3 added `chronos-differential/2`, which `compare` writes for `chronos-observation/2` files; the kind
    // `differential-report` names either version.
    let found = report.get("schema").and_then(Json::as_str);
    let accepted = found == Some(schema)
        || (schema == crate::differential::DIFFERENTIAL
            && found == Some(crate::differential::DIFFERENTIAL_2));
    if !accepted {
        problems.push(format!("{path} is not a {schema} report"));
    }
    let discrepancies = report
        .get("verdicts")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter(|v| v.get("verdict").and_then(Json::as_str) == Some("discrepancy"))
        .count() as i128;
    if report.get("discrepancies").and_then(Json::as_int) != Some(discrepancies)
        || results
            .get("invariants")
            .and_then(|i| i.get("discrepancies"))
            .and_then(Json::as_int)
            != Some(discrepancies)
    {
        problems.push(format!(
            "{path}'s discrepancies differ from its verdicts or the manifest"
        ));
    }
    problems
}

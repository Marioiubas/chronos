//! `accept`, `contract`, and `contract-check` (ADR-0048): CodeProof acceptance reports from verified `scenario`
//! bundles, regression contracts saved from them, and contracts checked by running their scenario again. File I/O and
//! the time of writing live here; what the files hold is built by [`crate::acceptance`].

use super::scenario_run;
use crate::acceptance::{self, Bundle, Expect, CONTRACT_FILE, POLICY_FILE, SCENARIO_FILE};
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::verify::{manifests, verify};
use crate::evidence::Json;
use crate::provenance::BuildProvenance;
use std::fs;
use std::path::{Path, PathBuf};

/// The time of writing, `YYYY-MM-DDTHH:MM:SSZ`. This is the only wall-clock read in Chronos; it names when a report
/// was written and decides nothing.
pub fn now() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    acceptance::rfc3339(seconds)
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path)
        .map_err(|e| Error::Argument(format!("Cannot read {}: {e}", path.display())))
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Reads a bundle after `verify-evidence`'s checks; a bundle with any problem is refused.
pub fn load(manifest: &Path) -> Result<Bundle> {
    let verdict = verify(manifest, false)?;
    if !verdict.problems.is_empty() {
        return Err(Error::Argument(format!(
            "{} does not verify, so it is not converted: {}",
            manifest.display(),
            verdict.problems.join("; ")
        )));
    }
    let directory = manifest.parent().unwrap_or(Path::new("."));
    let manifest_text = read(manifest)?;
    let json = Json::parse(&manifest_text)?;
    if json.get("command").and_then(Json::as_str) != Some("scenario") {
        return Err(Error::Argument(format!(
            "{} was not written by scenario; only scenario bundles become acceptance reports",
            manifest.display()
        )));
    }
    let report_file = json
        .get("results")
        .and_then(|r| r.get("invariants"))
        .and_then(|i| i.get("report"))
        .and_then(Json::as_str)
        .ok_or_else(|| {
            Error::Argument(format!("{} names no invariant report", manifest.display()))
        })?
        .to_string();
    let artifacts = json
        .get("results")
        .and_then(|r| r.get("artifacts"))
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    let of_kind = |kind: &str| {
        artifacts
            .iter()
            .find(|a| a.get("kind").and_then(Json::as_str) == Some(kind))
            .and_then(|a| a.get("path"))
            .and_then(Json::as_str)
            .map(str::to_string)
    };
    let trace_file = of_kind("trace-json-lines")
        .ok_or_else(|| Error::Argument(format!("{} lists no JSON trace", manifest.display())))?;
    let report_text = read(&directory.join(&report_file))?;
    let trace_text = read(&directory.join(&trace_file))?;
    let header = trace_text
        .lines()
        .next()
        .ok_or_else(|| Error::Argument(format!("{trace_file} is empty")))?;
    let run_file = match of_kind("run-file") {
        Some(file) => {
            let bytes = fs::read(directory.join(&file))
                .map_err(|e| Error::Argument(format!("Cannot read {file}: {e}")))?;
            Some((file, sha256::hex_digest(&bytes)))
        }
        None => None,
    };
    Ok(Bundle {
        manifest_file: name_of(manifest),
        manifest_sha256: sha256::hex_digest(manifest_text.as_bytes()),
        manifest: json,
        report_sha256: sha256::hex_digest(report_text.as_bytes()),
        report: Json::parse(&report_text)?,
        report_file,
        trace_sha256: sha256::hex_digest(trace_text.as_bytes()),
        trace_header: Json::parse(header)?,
        trace_file,
        run_file,
    })
}

/// The manifests a path names, all `scenario` bundles, or a refusal.
fn scenario_manifests(path: &Path) -> Result<Vec<PathBuf>> {
    let (found, problems) = manifests(path)?;
    if !problems.is_empty() {
        return Err(Error::Argument(problems.join("; ")));
    }
    Ok(found)
}

/// Writes `text` into `directory/file`, creating the directory.
fn write(directory: &Path, file: &str, text: &str) -> Result<PathBuf> {
    fs::create_dir_all(directory)
        .map_err(|e| Error::State(format!("Cannot create {}: {e}", directory.display())))?;
    let path = directory.join(file);
    fs::write(&path, text)
        .map_err(|e| Error::State(format!("Cannot write {}: {e}", path.display())))?;
    Ok(path)
}

/// `accept MANIFEST|DIR OUT [at=TIME]`: every bundle is loaded and converted before anything is written.
pub fn accept(path: &str, out: &str, at: &str) -> Result<Vec<String>> {
    let mut reports = Vec::new();
    for manifest in scenario_manifests(Path::new(path))? {
        let bundle = load(&manifest)?;
        let name = bundle
            .manifest
            .get("experiment")
            .and_then(Json::as_str)
            .unwrap_or("run")
            .to_string();
        reports.push((name, acceptance::acceptance(&bundle, at)?));
    }
    let mut lines = Vec::new();
    for (name, report) in reports {
        let file = format!("{name}-acceptance.json");
        let text = report.pretty() + "\n";
        write(Path::new(out), &file, &text)?;
        let checks = report.get("checks").and_then(Json::as_array).unwrap_or(&[]);
        let count = |v: &str| {
            checks
                .iter()
                .filter(|c| c.get("verdict").and_then(Json::as_str) == Some(v))
                .count()
        };
        lines.push(format!(
            "wrote {} (acceptance report 1.0.0, {}: {} checks, {} pass, {} fail, {} info; unsealed)",
            Path::new(out).join(&file).display(),
            report.get("verdict").and_then(Json::as_str).unwrap_or(""),
            checks.len(),
            count("pass"),
            count("fail"),
            count("info"),
        ));
    }
    Ok(lines)
}

/// `contract MANIFEST DIR expect=fixed|detected|exercised [checks=ID,...]`: saves a counterexample into a new directory.
pub fn contract(
    manifest: &str,
    dir: &str,
    expect: Expect,
    checks: Option<Vec<String>>,
) -> Result<Vec<String>> {
    let target = Path::new(dir);
    if target.exists()
        && fs::read_dir(target)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(Error::Argument(format!(
            "{dir} exists and is not empty; a contract is written into a new directory"
        )));
    }
    let bundle = load(Path::new(manifest))?;
    let saved = acceptance::contract(&bundle, expect, checks.as_deref())?;
    let scenario = acceptance::scenario_text(&bundle)?.to_string();
    let mut lines = Vec::new();
    for (file, text) in [
        (SCENARIO_FILE, scenario),
        (CONTRACT_FILE, saved.contract.pretty() + "\n"),
        (POLICY_FILE, saved.policy.clone()),
    ] {
        lines.push(format!("wrote {}", write(target, file, &text)?.display()));
    }
    let count = saved
        .contract
        .get("checks")
        .and_then(Json::as_array)
        .map_or(0, <[Json]>::len);
    lines.push(format!(
        "# contract: expect={} over {count} checks; pin {POLICY_FILE} by its SHA-256 ({}) in CodeProof's pipeline",
        expect.word(),
        sha256::hex_digest(saved.policy.as_bytes())
    ));
    Ok(lines)
}

/// What `contract-check` printed, and its exit status.
pub struct Checked {
    pub lines: Vec<String>,
    pub status: i32,
}

/// `contract-check DIR OUT [at=TIME]`: runs the saved scenario into OUT, writes its acceptance report, and judges
/// every contracted check.
pub fn contract_check(dir: &str, out: &str, at: &str, build: &BuildProvenance) -> Result<Checked> {
    let base = Path::new(dir);
    let contract_text = read(&base.join(CONTRACT_FILE))?;
    let contract = Json::parse(&contract_text)?;
    let scenario_path = base.join(SCENARIO_FILE);
    let scenario = read(&scenario_path)?;
    let policy = read(&base.join(POLICY_FILE))?;
    acceptance::check_contract_files(&contract, &scenario, &policy)?;
    let name = contract
        .get("name")
        .and_then(Json::as_str)
        .ok_or_else(|| Error::Argument("The contract names no scenario".into()))?
        .to_string();
    let opened = scenario_run::open(&scenario_path.to_string_lossy())?;
    let written = scenario_run::run(&opened, out, build)?;
    let manifest = Path::new(out).join(format!("{name}-scenario-evidence.json"));
    let bundle = load(&manifest)?;
    let report = acceptance::acceptance(&bundle, at)?;
    let file = format!("{name}-acceptance.json");
    let report_text = report.pretty() + "\n";
    let mut lines = written.lines;
    lines.push(format!(
        "wrote {}",
        write(Path::new(out), &file, &report_text)?.display()
    ));
    let captured = contract
        .get("captured")
        .and_then(|c| c.get("trace_sha256"))
        .and_then(Json::as_str)
        .unwrap_or("");
    let now = bundle
        .trace_header
        .get("trace_sha256")
        .and_then(Json::as_str)
        .unwrap_or("");
    lines.push(if captured == now {
        "# trace: the same as when the contract was saved".to_string()
    } else {
        "# trace: differs from the one saved (information only: a code change may change the trace)"
            .to_string()
    });
    let judged = acceptance::judge(&contract, &report)?;
    let mut status = 0;
    for j in &judged {
        if !j.met {
            status = 1;
        }
        lines.push(format!(
            "# {} {}: expected {}, observed {}",
            if j.met { "met" } else { "NOT MET" },
            j.id,
            j.expectation,
            j.observed
        ));
    }
    let judgement = acceptance::contract_report(
        &contract,
        &sha256::hex_digest(contract_text.as_bytes()),
        &report,
        &file,
        &sha256::hex_digest(report_text.as_bytes()),
        &judged,
        at,
    )?;
    let judgement_file = format!("{name}-contract-acceptance.json");
    lines.push(format!(
        "wrote {} (acceptance report 1.0.0 of the contract, {}; unsealed)",
        write(
            Path::new(out),
            &judgement_file,
            &(judgement.pretty() + "\n")
        )?
        .display(),
        judgement
            .get("verdict")
            .and_then(Json::as_str)
            .unwrap_or("")
    ));
    lines.push(format!(
        "# contract: {} of {} checks met",
        judged.iter().filter(|j| j.met).count(),
        judged.len()
    ));
    Ok(Checked { lines, status })
}

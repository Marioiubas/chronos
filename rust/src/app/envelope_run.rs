//! `envelope MANIFEST|DIR OUT [bind=REPO]` (ADR-0050): IntelligenceOS evidence envelopes v1 from verified Chronos
//! bundles. File I/O lives here; what an envelope holds is built by [`crate::envelope`]. Chronos writes the files and
//! ingests nothing: an operator runs `intelos ingest envelope FILE`.

use crate::digest::sha256;
use crate::envelope::{self, Input};
use crate::error::{Error, Result};
use crate::evidence::verify::{manifests, verify};
use crate::evidence::Json;
use std::fs;
use std::path::{Path, PathBuf};

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path)
        .map_err(|e| Error::Argument(format!("Cannot read {}: {e}", path.display())))
}

fn absolute(path: &Path) -> Result<String> {
    fs::canonicalize(path)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| Error::Argument(format!("Cannot resolve {}: {e}", path.display())))
}

/// The file of the first artifact of `kind` the manifest lists, read from the bundle's directory.
fn artifact(manifest: &Json, directory: &Path, kind: &str) -> Result<Option<String>> {
    let path = manifest
        .get("results")
        .and_then(|r| r.get("artifacts"))
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .find(|a| a.get("kind").and_then(Json::as_str) == Some(kind))
        .and_then(|a| a.get("path"))
        .and_then(Json::as_str);
    path.map(|p| read(&directory.join(p))).transpose()
}

/// One envelope for one manifest, after `verify-evidence`'s checks.
fn one(manifest_path: &Path, bind: Option<&str>) -> Result<(String, Json)> {
    let verdict = verify(manifest_path, false)?;
    if !verdict.problems.is_empty() {
        return Err(Error::Argument(format!(
            "{} does not verify, so no envelope is written: {}",
            manifest_path.display(),
            verdict.problems.join("; ")
        )));
    }
    let directory = manifest_path.parent().unwrap_or(Path::new("."));
    let text = read(manifest_path)?;
    let manifest = Json::parse(&text)?;
    let invariants = match manifest
        .get("results")
        .and_then(|r| r.get("invariants"))
        .and_then(|i| i.get("report"))
        .and_then(Json::as_str)
    {
        Some(report) => Some(Json::parse(&read(&directory.join(report))?)?),
        None => None,
    };
    let cells = artifact(&manifest, directory, "exploration-cells-table")?;
    let bound = match bind {
        Some(repo) => Some((absolute(Path::new(repo))?, absolute(manifest_path)?)),
        None => None,
    };
    let manifest_file = manifest_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let manifest_sha256 = sha256::hex_digest(text.as_bytes());
    let built = envelope::envelope(&Input {
        manifest_file: &manifest_file,
        manifest_sha256: &manifest_sha256,
        manifest: &manifest,
        invariants: invariants.as_ref(),
        cells: cells.as_deref(),
        bind: bound.as_ref().map(|(r, m)| (r.as_str(), m.as_str())),
    })?;
    let name = format!(
        "{}-{}-envelope.json",
        manifest
            .get("experiment")
            .and_then(Json::as_str)
            .unwrap_or("run"),
        manifest
            .get("command")
            .and_then(Json::as_str)
            .unwrap_or("bundle")
    );
    Ok((name, built))
}

/// `envelope MANIFEST|DIR OUT [bind=REPO]`: every bundle is converted before anything is written.
pub fn envelope(path: &str, out: &str, bind: Option<&str>) -> Result<Vec<String>> {
    let (found, problems) = manifests(Path::new(path))?;
    if !problems.is_empty() {
        return Err(Error::Argument(problems.join("; ")));
    }
    let mut built = Vec::new();
    for manifest in found {
        built.push(one(&manifest, bind)?);
    }
    fs::create_dir_all(out).map_err(|e| Error::State(format!("Cannot create {out}: {e}")))?;
    let mut lines = Vec::new();
    for (name, json) in built {
        let file: PathBuf = Path::new(out).join(&name);
        fs::write(&file, json.pretty() + "\n")
            .map_err(|e| Error::State(format!("Cannot write {}: {e}", file.display())))?;
        let field = |k: &str| json.get(k).and_then(Json::as_str).unwrap_or("").to_string();
        lines.push(format!(
            "wrote {} ({} {} {}: {})",
            file.display(),
            field("kind"),
            field("status"),
            field("subject"),
            field("title")
        ));
    }
    lines.push(format!(
        "# {} envelopes (IntelligenceOS evidence envelope v1); ingest each with: intelos ingest envelope FILE",
        lines.len()
    ));
    Ok(lines)
}

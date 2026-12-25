//! The source manifest (`chronos-sources/1`, ADR-0042): every file a build of this package reads, with its size and
//! SHA-256, one line each in byte order of the path. Its own SHA-256 is the package's source digest.
//!
//! The manifest covers the package's inputs (`Cargo.toml`, `Cargo.lock`, `build.rs`, and everything under `src/`
//! and `tests/`, where the embedded font and the test fixtures live) and nothing it generates: `target/` is not a
//! root. A symbolic link, a name that is not UTF-8, or a name with a line break is refused rather than skipped, so the
//! manifest never silently leaves out something the compiler might read.
//!
//! This file stands alone apart from `super::sha256`, so `build.rs` includes it with `#[path]` next to the SHA-256
//! file, and the build and the running program compute the same manifest.

use super::sha256;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The first word of the manifest's header line.
pub const SCHEMA: &str = "chronos-sources/1";

/// The files and directories of the package a build reads, relative to the package root.
pub const ROOTS: [&str; 5] = ["Cargo.toml", "Cargo.lock", "build.rs", "src", "tests"];

/// One file: its path relative to the package root (with `/`), its size, and its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Every source file, ordered by path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceManifest {
    pub entries: Vec<Entry>,
}

impl SourceManifest {
    /// The manifest of the package at `root`; a root that does not exist is left out (a package without `tests/`).
    pub fn of(root: &Path) -> Result<SourceManifest, String> {
        let mut found = BTreeMap::new();
        for name in ROOTS {
            let path = root.join(name);
            match fs::symlink_metadata(&path) {
                Ok(_) => collect(&path, name.to_string(), &mut found)?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("Cannot read {}: {error}", path.display())),
            }
        }
        Ok(SourceManifest {
            entries: found.into_values().collect(),
        })
    }

    /// The manifest as text: a header with the file count, then `SHA256 BYTES PATH` per file.
    pub fn text(&self) -> String {
        let mut text = format!("# {SCHEMA} files={}\n", self.entries.len());
        for entry in &self.entries {
            text.push_str(&format!(
                "{} {} {}\n",
                entry.sha256, entry.bytes, entry.path
            ));
        }
        text
    }

    /// The SHA-256 of [`SourceManifest::text`]: the package's source digest.
    pub fn digest(&self) -> String {
        sha256::hex_digest(self.text().as_bytes())
    }

    /// Reads [`SourceManifest::text`] back, refusing anything it would not have written.
    pub fn parse(text: &str) -> Result<SourceManifest, String> {
        let mut lines = text.split('\n');
        let header = lines.next().unwrap_or_default();
        let count: usize = header
            .strip_prefix(&format!("# {SCHEMA} files="))
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| format!("Not a {SCHEMA} manifest: {header}"))?;
        let mut entries: Vec<Entry> = Vec::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(3, ' ');
            let (Some(digest), Some(bytes), Some(path)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return Err(format!(
                    "A manifest line needs a digest, a size, and a path: {line}"
                ));
            };
            if !sha256::is_hex_digest(digest) {
                return Err(format!("Not a SHA-256 digest: {digest}"));
            }
            let bytes = bytes.parse().map_err(|_| format!("Not a size: {bytes}"))?;
            if entries
                .last()
                .is_some_and(|last| last.path.as_str() >= path)
            {
                return Err(format!(
                    "Manifest paths must be in order, without repeats: {path}"
                ));
            }
            entries.push(Entry {
                path: path.to_string(),
                bytes,
                sha256: digest.to_string(),
            });
        }
        if entries.len() != count || !text.ends_with('\n') {
            return Err(format!(
                "The manifest names {count} files but lists {}",
                entries.len()
            ));
        }
        Ok(SourceManifest { entries })
    }

    /// What differs from `other` (as `changed`, `added`, or `removed` with the path), in path order.
    pub fn differences(&self, other: &SourceManifest) -> Vec<String> {
        let mine: BTreeMap<&str, &Entry> =
            self.entries.iter().map(|e| (e.path.as_str(), e)).collect();
        let theirs: BTreeMap<&str, &Entry> =
            other.entries.iter().map(|e| (e.path.as_str(), e)).collect();
        let mut paths: Vec<&str> = mine.keys().chain(theirs.keys()).copied().collect();
        paths.sort_unstable();
        paths.dedup();
        let mut found = Vec::new();
        for path in paths {
            match (mine.get(path), theirs.get(path)) {
                (Some(a), Some(b)) if a != b => found.push(format!("changed {path}")),
                (Some(_), None) => found.push(format!("removed {path}")),
                (None, Some(_)) => found.push(format!("added {path}")),
                _ => {}
            }
        }
        found
    }
}

fn collect(
    path: &Path,
    relative: String,
    found: &mut BTreeMap<String, Entry>,
) -> Result<(), String> {
    if relative.contains(['\n', '\r']) {
        return Err(format!(
            "A source path with a line break cannot be listed: {relative:?}"
        ));
    }
    let metadata =
        fs::symlink_metadata(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    if metadata.file_type().is_symlink() {
        return Err(format!(
            "Symbolic links are not hashed; replace {relative} with the file itself"
        ));
    }
    if metadata.is_dir() {
        let listing =
            fs::read_dir(path).map_err(|e| format!("Cannot list {}: {e}", path.display()))?;
        for item in listing {
            let item = item.map_err(|e| format!("Cannot list {}: {e}", path.display()))?;
            let name = item.file_name();
            let Some(name) = name.to_str() else {
                return Err(format!("A name under {relative} is not UTF-8: {name:?}"));
            };
            collect(&item.path(), format!("{relative}/{name}"), found)?;
        }
        return Ok(());
    }
    if !metadata.is_file() {
        return Err(format!("Not a regular file: {relative}"));
    }
    let bytes = fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    found.insert(
        relative.clone(),
        Entry {
            path: relative,
            bytes: bytes.len() as u64,
            sha256: sha256::hex_digest(&bytes),
        },
    );
    Ok(())
}

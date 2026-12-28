//! Reading hand-written JSON files strictly: a regression corpus entry and a campaign file (ADR-0066 P5 and P6). An
//! unknown, repeated or missing key is refused, and a file named with a SHA-256 must have it.

use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::Json;
use std::fs;
use std::path::{Path, PathBuf};

/// What a file says of a fact nobody wrote down at the time. It is never guessed afterwards.
pub const NOT_RECORDED: &str = "not recorded";

pub struct Reader<'a> {
    pub file: &'a Path,
    /// What the file is, as its messages say: "entry" or "campaign".
    pub what: &'static str,
    /// Files read and found to have the stated digest.
    pub files: usize,
    pub not_recorded: usize,
}

impl Reader<'_> {
    pub fn refuse<T>(&self, why: impl std::fmt::Display) -> Result<T> {
        Err(Error::Argument(format!("{}: {why}", self.file.display())))
    }

    /// The object at `place`, if it has exactly `keys`.
    pub fn object<'j>(&self, json: &'j Json, place: &str, keys: &[&str]) -> Result<&'j Json> {
        let Json::Object(fields) = json else {
            return self.refuse(format!("{place} is not an object"));
        };
        for (i, (key, _)) in fields.iter().enumerate() {
            if !keys.contains(&key.as_str()) {
                return self.refuse(format!("unknown key {key} in {place}"));
            }
            if fields[..i].iter().any(|(k, _)| k == key) {
                return self.refuse(format!("{key} is given twice in {place}"));
            }
        }
        match keys.iter().find(|k| json.get(k).is_none()) {
            Some(key) if self.what == "entry" => self.refuse(format!(
                "{place} has no {key}; write \"{NOT_RECORDED}\" if it was not recorded"
            )),
            Some(key) => self.refuse(format!("{place} has no {key}")),
            None => Ok(json),
        }
    }

    pub fn text(&mut self, json: &Json, place: &str, key: &str) -> Result<String> {
        match json.get(key).and_then(Json::as_str) {
            Some(NOT_RECORDED) => {
                self.not_recorded += 1;
                Ok(NOT_RECORDED.into())
            }
            Some(text) if !text.trim().is_empty() => Ok(text.into()),
            _ => self.refuse(format!("{key} in {place} is not a text")),
        }
    }

    pub fn known(&mut self, json: &Json, place: &str, key: &str) -> Result<String> {
        match self.text(json, place, key)?.as_str() {
            NOT_RECORDED => self.refuse(format!("{key} in {place} cannot be \"{NOT_RECORDED}\"")),
            text => Ok(text.into()),
        }
    }

    pub fn hex(&self, text: &str, place: &str, length: usize) -> Result<()> {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if text != NOT_RECORDED && !(text.len() == length && text.bytes().all(hex)) {
            return self.refuse(format!("{place} is not {length} lowercase hex digits"));
        }
        Ok(())
    }

    /// A commit's name: 40 lowercase hex digits, or 64 as well where the file's version allows it (ADR-0074).
    pub fn commit(&self, text: &str, place: &str, sha256: bool) -> Result<()> {
        if sha256 && text.len() == 64 {
            return self.hex(text, place, 64);
        }
        match self.hex(text, place, 40) {
            Err(_) if sha256 => {
                self.refuse(format!("{place} is not 40 or 64 lowercase hex digits"))
            }
            found => found,
        }
    }

    /// The list under `key`, or `None` if it was not recorded. An empty list would hide that nothing is known.
    pub fn list<'j>(&mut self, json: &'j Json, key: &str) -> Result<Option<&'j [Json]>> {
        match json.get(key) {
            Some(Json::Array(items)) if !items.is_empty() => Ok(Some(items)),
            Some(Json::Str(text)) if text == NOT_RECORDED => {
                self.not_recorded += 1;
                Ok(None)
            }
            _ => self.refuse(format!(
                "{key} is neither a list of at least one item nor \"{NOT_RECORDED}\""
            )),
        }
    }

    /// A file beside the entry, by a relative path.
    pub fn beside(&self, name: &str) -> Result<PathBuf> {
        if Path::new(name).is_absolute() {
            return self.refuse(format!("{name} is not relative to the {}", self.what));
        }
        let path = self.file.parent().unwrap_or(Path::new(".")).join(name);
        if path.is_file() {
            Ok(path)
        } else {
            self.refuse(format!("there is no file {name}"))
        }
    }

    /// A `{file, sha256}` pair whose file has that digest.
    pub fn pinned(&mut self, json: &Json, place: &str) -> Result<PathBuf> {
        self.object(json, place, &["file", "sha256"])?;
        let name = self.known(json, place, "file")?;
        let expected = self.known(json, place, "sha256")?;
        self.hex(&expected, &format!("sha256 in {place}"), 64)?;
        let path = self.beside(&name)?;
        let bytes = fs::read(&path)
            .map_err(|e| Error::Argument(format!("Cannot read {}: {e}", path.display())))?;
        let actual = sha256::hex_digest(&bytes);
        if actual != expected {
            return self.refuse(format!(
                "{name} has the SHA-256 {actual}, not {expected} as the {} says",
                self.what
            ));
        }
        self.files += 1;
        Ok(path)
    }
}

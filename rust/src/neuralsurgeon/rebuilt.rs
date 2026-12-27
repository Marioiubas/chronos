//! The disk as the notes say it was left. The checks and the outcome read this one; it shares no code with the model's
//! own [`disk`](super::disk), so it does not share its mistakes.

use super::{Content, Finding, Meta, Note, Record};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Default)]
pub struct Rebuilt {
    /// Where each name points to, and what each of those files says. `None`: it is not whole.
    names: BTreeMap<String, usize>,
    files: Vec<Option<Content>>,
    /// Which file a process means when it writes under a temporary name.
    opened: HashMap<(u64, String), usize>,
    /// The directory of each command that trains.
    dirs: BTreeMap<u64, String>,
}

impl Rebuilt {
    /// Follows one note.
    pub fn follow(&mut self, note: &Note) {
        match note {
            Note::DirReady { command, dir, .. } => {
                self.dirs.insert(*command, dir.clone());
            }
            Note::Opened { command, path } => {
                let id = match self.names.get(path) {
                    Some(&id) => {
                        self.files[id] = None;
                        id
                    }
                    None => self.create(path),
                };
                self.opened.insert((*command, path.clone()), id);
            }
            Note::Wrote {
                command,
                path,
                content,
                ok: true,
            } => {
                if let Some(&id) = self.opened.get(&(*command, path.clone())) {
                    self.files[id] = Some(content.clone());
                }
            }
            Note::Renamed {
                from, to, ok: true, ..
            } => {
                if let Some(id) = self.names.remove(from) {
                    self.names.insert(to.clone(), id);
                }
            }
            Note::Removed { path, .. } => {
                self.names.remove(path);
            }
            Note::CopyMade { path, ok: true, .. } => {
                self.create(path);
            }
            Note::CopyFilled {
                path,
                adapter,
                ok: true,
                ..
            } => {
                if let Some(&id) = self.names.get(path) {
                    let adapter = adapter.clone();
                    self.files[id] = Some(Content::Files { adapter });
                }
            }
            _ => {}
        }
    }

    fn create(&mut self, path: &str) -> usize {
        self.files.push(None);
        self.names.insert(path.into(), self.files.len() - 1);
        self.files.len() - 1
    }

    #[cfg(test)]
    pub fn is_there(&self, path: &str) -> bool {
        self.names.contains_key(path)
    }

    /// What is there under a temporary name.
    #[cfg(test)]
    pub fn temporary(&self) -> impl Iterator<Item = &str> {
        let names = self.names.keys().map(String::as_str);
        names.filter(|name| name.ends_with(".tmp"))
    }

    /// The content of a whole file.
    pub fn whole(&self, path: &str) -> Option<&Content> {
        self.files[*self.names.get(path)?].as_ref()
    }

    pub fn dir_of(&self, command: u64) -> Option<&str> {
        self.dirs.get(&command).map(String::as_str)
    }

    /// Every run directory once.
    pub fn dirs(&self) -> BTreeSet<&str> {
        self.dirs.values().map(String::as_str).collect()
    }

    pub fn meta(&self, dir: &str) -> Option<Meta> {
        match self.whole(&format!("runs/{dir}/meta.json"))? {
            Content::Meta(meta) => Some(*meta),
            _ => None,
        }
    }

    pub fn findings(&self, dir: &str) -> Option<&[Finding]> {
        match self.whole(&format!("runs/{dir}/findings.json"))? {
            Content::Findings(findings) => Some(findings),
            _ => None,
        }
    }

    /// The steps that a directory has both kinds of numbers for, from one command.
    pub fn rows(&self, dir: &str, command: u64) -> BTreeSet<i64> {
        let of = |kind: &str| -> BTreeSet<i64> {
            let start = format!("runs/{dir}/{kind}/part-");
            let parts = self.under(&start).filter_map(|(_, content)| match content {
                Some(Content::Rows {
                    command: by,
                    first,
                    last,
                }) if *by == command => Some(*first..=*last),
                _ => None,
            });
            parts.flatten().collect()
        };
        let scalars = of("scalars");
        of("stats").intersection(&scalars).copied().collect()
    }

    /// The snapshots of a run: each step, and whether its second file is there and whole.
    pub fn snapshots(&self, dir: &str) -> BTreeMap<i64, bool> {
        let start = format!("runs/{dir}/snapshots/step-");
        let steps = self
            .under(&start)
            .filter_map(|(name, _)| name[start.len()..].parse::<i64>().ok());
        let state = |step: &i64| format!("runs/{dir}/snapshots/state-{step}");
        steps
            .map(|step| (step, self.whole(&state(&step)).is_some()))
            .collect()
    }

    /// The registered adapters whose record can be read.
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.under("registry/adapters/")
            .filter_map(|(_, content)| match content {
                Some(Content::Record(record)) => Some(record),
                _ => None,
            })
    }

    /// Whether an adapter's files are there, and are its own.
    pub fn has_files(&self, adapter: &str) -> bool {
        let files = self.whole(&format!("registry/files/{adapter}"));
        matches!(files, Some(Content::Files { adapter: a }) if a == adapter)
    }

    fn under<'a>(&'a self, start: &'a str) -> impl Iterator<Item = (&'a str, Option<&'a Content>)> {
        self.names
            .iter()
            .filter(move |(name, _)| name.starts_with(start) && !name.ends_with(".tmp"))
            .map(|(name, &id)| (name.as_str(), self.files[id].as_ref()))
    }
}

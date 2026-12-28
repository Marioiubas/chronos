//! The disk that the processes share, and where NeuralSurgeon keeps what. The checker does not use this file: it
//! rebuilds the disk its own way.

use super::{Content, Event, File, Version};
use std::collections::{BTreeMap, BTreeSet};

/// The names of files. The two halves of a `File` that share a name differ only in what they say.
pub fn path(dir: &str, file: File, number: i64) -> String {
    match file {
        File::Stats => format!("runs/{dir}/stats/part-{number}"),
        File::Scalars => format!("runs/{dir}/scalars/part-{number}"),
        File::Meta | File::FinalMeta => format!("runs/{dir}/meta.json"),
        File::Snapshot => format!("runs/{dir}/snapshots/step-{number}"),
        File::State => format!("runs/{dir}/snapshots/state-{number}"),
        File::Findings => format!("runs/{dir}/findings.json"),
        File::Tensors => format!("runs/{dir}/tensors.json"),
        File::Cache => "registry/filehash.json".into(),
        // Here `dir` is the adapter.
        File::Record => format!("registry/adapters/{dir}.json"),
    }
}

/// The directory of an adapter's files.
pub fn files_of(adapter: &str) -> String {
    format!("registry/files/{adapter}")
}

/// The temporary name. Before the repair every process used the same one.
pub fn temporary(version: Version, path: &str, command: u64) -> String {
    match version {
        Version::Found => format!("{path}.tmp"),
        _ => format!("{path}.{command}.tmp"),
    }
}

/// What a reader finds under a name.
pub enum Found<'a> {
    Nothing,
    /// The file is cut short, or not yet written.
    Half,
    Whole(&'a Content),
}

/// Names point to files, as on a real disk: who has a file open goes on writing to it when its name changes.
#[derive(Debug, Default)]
pub struct Disk {
    names: BTreeMap<String, usize>,
    /// `None` for one that is not whole.
    files: Vec<Option<Content>>,
    dirs: BTreeSet<String>,
    events: BTreeMap<String, Vec<Event>>,
    pub full: bool,
    /// When each run that goes on last said so.
    heartbeats: BTreeMap<String, i64>,
    /// The registry's lock. The system frees it when its process dies.
    lock: Option<u64>,
}

impl Disk {
    /// Opens for writing: a file that is there is emptied. An empty file needs no room.
    pub fn open(&mut self, name: &str) -> usize {
        if let Some(&id) = self.names.get(name) {
            self.files[id] = None;
            return id;
        }
        self.files.push(None);
        self.names.insert(name.into(), self.files.len() - 1);
        self.files.len() - 1
    }

    /// False when there is no room.
    pub fn write(&mut self, id: usize, content: Content) -> bool {
        if !self.full {
            self.files[id] = Some(content);
        }
        !self.full
    }

    /// Writes by name and not to an open file; false when the name is gone or there is no room.
    pub fn write_at(&mut self, name: &str, content: Content) -> bool {
        match self.names.get(name) {
            Some(&id) => self.write(id, content),
            None => false,
        }
    }

    /// False when `from` is not there.
    pub fn rename(&mut self, from: &str, to: &str) -> bool {
        match self.names.remove(from) {
            Some(id) => {
                self.names.insert(to.into(), id);
                true
            }
            None => false,
        }
    }

    pub fn remove(&mut self, name: &str) -> bool {
        self.names.remove(name).is_some()
    }

    pub fn exists(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    pub fn read(&self, name: &str) -> Found<'_> {
        match self.names.get(name).map(|&id| &self.files[id]) {
            None => Found::Nothing,
            Some(None) => Found::Half,
            Some(Some(content)) => Found::Whole(content),
        }
    }

    /// What is under each name that starts with this, temporary ones left out; `None` for a file that is not whole.
    pub fn within<'a>(
        &'a self,
        start: &'a str,
    ) -> impl Iterator<Item = (&'a str, Option<&'a Content>)> {
        self.names
            .range(start.to_string()..)
            .take_while(move |(name, _)| name.starts_with(start))
            .filter(|(name, _)| !name.ends_with(".tmp"))
            .map(|(name, &id)| (name.as_str(), self.files[id].as_ref()))
    }

    /// False when it was there already.
    pub fn make_dir(&mut self, dir: &str) -> bool {
        self.dirs.insert(dir.into())
    }

    /// `name`, `name-2`, `name-3` and so on: the first that no directory has.
    pub fn free_name(&self, name: &str) -> String {
        let mut dir = name.to_string();
        let mut i = 1;
        while self.dirs.contains(&dir) {
            i += 1;
            dir = format!("{name}-{i}");
        }
        dir
    }

    /// Adds a line to a run's `events.jsonl`; false when there is no room.
    pub fn append(&mut self, dir: &str, event: Event) -> bool {
        if !self.full {
            self.events.entry(dir.into()).or_default().push(event);
        }
        !self.full
    }

    pub fn events(&self, dir: &str) -> &[Event] {
        self.events.get(dir).map_or(&[], Vec::as_slice)
    }

    /// `control/live.json` is written. Without room the one before stays.
    pub fn beat(&mut self, dir: &str, now: i64) {
        if !self.full {
            self.heartbeats.insert(dir.into(), now);
        }
    }

    pub fn stop_heartbeat(&mut self, dir: &str) {
        self.heartbeats.remove(dir);
    }

    /// Whether a run has a heartbeat that is not older than this.
    pub fn is_live(&self, dir: &str, now: i64, max_age: i64) -> bool {
        let last = self.heartbeats.get(dir);
        last.is_some_and(|last| now - last <= max_age)
    }

    pub fn try_lock(&mut self, command: u64) -> bool {
        let free = self.lock.is_none();
        if free {
            self.lock = Some(command);
        }
        free
    }

    pub fn holds(&self, command: u64) -> bool {
        self.lock == Some(command)
    }

    /// Frees the lock if this process has it.
    pub fn unlock(&mut self, command: u64) {
        if self.lock == Some(command) {
            self.lock = None;
        }
    }
}

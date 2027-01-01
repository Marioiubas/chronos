//! The two files the writers share, and how CodeProof reads the log (`read`, `verify_entries`, `revocations`,
//! `layer_serials` in `src/accept/translog.rs`). The checker does not use this file: it reads the log its own way.

use super::{Entry, Kind, State};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// A piece of a line: an entry's whole text, or the first half of one.
#[derive(Debug, Clone)]
struct Piece {
    entry: Rc<Entry>,
    whole: bool,
}

/// The log's text. A line holds more than one piece when a writer added to a line another had not ended.
#[derive(Debug, Clone, Default)]
pub struct LogFile {
    lines: Vec<Vec<Piece>>,
    /// The last line has no newline yet.
    open: bool,
    exists: bool,
}

impl LogFile {
    /// Opening the file to append, without a write: an empty file is there.
    pub fn create(&mut self) {
        self.exists = true;
    }

    /// The last line has no newline.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// `write` at the end of the file, creating it if needed.
    pub fn write_entry(&mut self, entry: Rc<Entry>, whole: bool) {
        self.exists = true;
        if !self.open {
            self.lines.push(Vec::new());
            self.open = true;
        }
        self.lines
            .last_mut()
            .expect("a line is open")
            .push(Piece { entry, whole });
    }

    /// After a line that has ended, this makes a blank one.
    pub fn write_newline(&mut self) {
        if !self.open {
            self.lines.push(Vec::new());
        }
        self.open = false;
    }

    /// `read` and then `verify_entries`: the entries, or the state that stops the command. A last line without a
    /// newline is read like any other.
    pub fn read(&self) -> Result<Vec<Rc<Entry>>, State> {
        let mut entries = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            match line.as_slice() {
                [Piece { entry, whole: true }] => entries.push(Rc::clone(entry)),
                _ => return Err(State::Unreadable),
            }
        }
        verify_entries(&entries)?;
        Ok(entries)
    }

    /// What `audit verify-log` finds: the chain, and no entry that relies on a key revoked before it.
    pub fn verify(&self) -> State {
        if !self.exists {
            return State::None;
        }
        match self.read() {
            Err(state) => state,
            Ok(entries) if revoked_signature(&entries) => State::Invalid,
            Ok(_) => State::Valid,
        }
    }

    pub fn exists(&self) -> bool {
        self.exists
    }
}

/// Sequence numbers from 0 without a gap, each entry linked to the one before it, no clock behind the one before.
fn verify_entries(entries: &[Rc<Entry>]) -> Result<(), State> {
    let mut before: Option<&Entry> = None;
    for (i, entry) in entries.iter().enumerate() {
        if entry.seq != i as u64
            || entry.parent != before.map(|b| b.command)
            || before.is_some_and(|b| entry.at < b.at)
        {
            return Err(State::Invalid);
        }
        before = Some(entry);
    }
    Ok(())
}

/// The keys revoked in the log and the entry that first revoked each.
pub fn revocations(entries: &[Rc<Entry>]) -> BTreeMap<&str, u64> {
    let mut first = BTreeMap::new();
    for entry in entries {
        if let (Kind::Revocation, Some(key)) = (entry.record.kind, &entry.record.key) {
            first.entry(key.as_str()).or_insert(entry.seq);
        }
    }
    first
}

fn revoked_signature(entries: &[Rc<Entry>]) -> bool {
    let revoked = revocations(entries);
    entries
        .iter()
        .filter(|e| e.record.kind != Kind::Revocation)
        .any(|e| {
            let key = e.record.key.as_deref();
            key.and_then(|k| revoked.get(k))
                .is_some_and(|&at| at < e.seq)
        })
}

/// The highest serial the log's decisions have for a layer signed with `key`. The gate here has no `--sign-key`, so
/// every logged decision counts.
pub fn floor(entries: &[Rc<Entry>], layer: &str, key: Option<&str>) -> Option<u64> {
    let decisions = entries
        .iter()
        .filter(|e| e.record.kind == Kind::Decision && e.record.key.as_deref() == key);
    decisions
        .filter_map(|e| e.record.layer.as_ref())
        .filter(|(name, _)| name == layer)
        .map(|(_, serial)| *serial)
        .max()
}

/// A lock file's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockText {
    Empty,
    /// Cut short, so that it names no host.
    Half(u64),
    /// The process that wrote it.
    Whole(u64),
}

#[derive(Debug)]
struct Lock {
    /// The process that created it. It writes through its open file, so its text cannot land in a lock another
    /// process created later under the same name.
    creator: u64,
    text: LockText,
}

/// What the writers share: the log, its lock, and which processes have ended.
#[derive(Debug, Default)]
pub struct Host {
    pub log: LogFile,
    lock: Option<Lock>,
    gone: BTreeSet<u64>,
}

impl Host {
    /// `create_new`: false when the file is there.
    pub fn create_lock(&mut self, command: u64) -> bool {
        if self.lock.is_some() {
            return false;
        }
        self.lock = Some(Lock {
            creator: command,
            text: LockText::Empty,
        });
        true
    }

    pub fn write_lock(&mut self, command: u64, whole: bool) {
        if let Some(lock) = self.lock.as_mut().filter(|l| l.creator == command) {
            lock.text = if whole {
                LockText::Whole(command)
            } else {
                LockText::Half(command)
            };
        }
    }

    /// `read_to_string(..).unwrap_or_default()`: a missing file reads as an empty one.
    pub fn lock_text(&self) -> LockText {
        self.lock.as_ref().map_or(LockText::Empty, |l| l.text)
    }

    /// Removes whatever lock is there now: false when there is none.
    pub fn remove_lock(&mut self) -> bool {
        self.lock.take().is_some()
    }

    pub fn end_process(&mut self, command: u64) {
        self.gone.insert(command);
    }

    pub fn is_gone(&self, command: u64) -> bool {
        self.gone.contains(&command)
    }
}

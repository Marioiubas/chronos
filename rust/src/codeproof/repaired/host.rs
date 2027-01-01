//! What the writers share: the log, and lock files that the operating system locks. A lock file is one thing and the
//! name `<log>.lock` another: a writer can hold a file that is no longer at the path.

use super::super::file::LogFile;
use super::super::Entry;
use super::Part;
use std::rc::Rc;

/// A lock file's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockText {
    Empty,
    /// The first half of a name. It gives the writer and its host, and has no end.
    Half(u64),
    /// The writer it names.
    Whole(u64),
}

#[derive(Debug)]
struct LockFile {
    text: LockText,
    /// Who has it locked. A process that ends lets go.
    locked_by: Option<u64>,
    /// When its text last changed.
    changed: i64,
}

/// A lock file, whether or not it is still at the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockId(usize);

#[derive(Debug, Default)]
pub struct Host {
    pub log: LogFile,
    /// How often something was written to the log, which a reader sees as its length.
    pub writes: u64,
    files: Vec<LockFile>,
    at_path: Option<LockId>,
}

impl Host {
    /// The file at the path that names nobody, with the time of its last change.
    pub fn nameless(&self) -> Option<(LockId, i64)> {
        let id = self.at_path?;
        let file = &self.files[id.0];
        // Half a name counts as none once its writer is gone. A living writer never leaves one.
        (!matches!(file.text, LockText::Whole(_))).then_some((id, file.changed))
    }

    /// `create_new`: none when a file is there.
    pub fn create_lock(&mut self, now: i64) -> Option<LockId> {
        if self.at_path.is_some() {
            return None;
        }
        let id = LockId(self.files.len());
        self.files.push(LockFile {
            text: LockText::Empty,
            locked_by: None,
            changed: now,
        });
        self.at_path = Some(id);
        Some(id)
    }

    /// The open file, wherever it is now.
    pub fn name_lock(&mut self, id: LockId, text: LockText, now: i64) {
        let file = &mut self.files[id.0];
        file.text = text;
        file.changed = now;
    }

    pub fn at_path(&self) -> Option<LockId> {
        self.at_path
    }

    pub fn text(&self, id: LockId) -> LockText {
        self.files[id.0].text
    }

    /// `flock`, without waiting.
    pub fn take_lock(&mut self, id: LockId, command: u64) -> bool {
        let file = &mut self.files[id.0];
        let free = file.locked_by.is_none();
        if free {
            file.locked_by = Some(command);
        }
        free
    }

    /// Removes whatever lock file is at the path now: false when there is none.
    pub fn remove_lock(&mut self) -> bool {
        self.at_path.take().is_some()
    }

    /// The process closes its files, or is gone: the system lets go of its locks.
    pub fn let_go(&mut self, command: u64) {
        for file in &mut self.files {
            if file.locked_by == Some(command) {
                file.locked_by = None;
            }
        }
    }

    /// One write of an entry: with the newline it owes the line before, and as much of it as `part` says.
    pub fn write_entry(&mut self, entry: &Rc<Entry>, fresh: bool, part: Part) {
        write(&mut self.log, entry, fresh, part);
        self.writes += 1;
    }

    pub fn take_back(&mut self, log: LogFile) {
        self.log = log;
        self.writes += 1;
    }
}

pub fn write(log: &mut LogFile, entry: &Rc<Entry>, fresh: bool, part: Part) {
    if fresh {
        log.write_newline();
    }
    log.write_entry(Rc::clone(entry), part != Part::Half);
    if part == Part::All {
        log.write_newline();
    }
}

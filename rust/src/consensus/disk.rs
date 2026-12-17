//! A server's stable storage when it has a disk (ADR-0038; Ongaro 2014, §3.8 and Figure 3.1): what survives a crash,
//! as Java's `Disk`. The server keeps its term, vote, log, and snapshot in memory and changes them at once; each change
//! is also a [`Write`] here, in the order the server makes it. A write is durable once a sync covers it:
//! [`Disk::sync`] makes every write made so far durable. Without a sync, [`Disk::restore`] keeps the durable state and
//! the first `kept` unsynced writes, and drops the rest, as a crash does.
//!
//! Every write is one record that reaches the disk whole or not at all: a term with its vote, one log entry, a
//! truncation, or a snapshot (written to a temporary file and renamed, as LogCabin does: §5.1.3, p. 56). A write of
//! several records, such as an AppendEntries carrying several entries, can therefore reach it in part.

use super::snapshot::Snapshot;
use super::values::LogEntry;
use super::values::Named;
use crate::core::NodeId;
use crate::error::{argument, state, Result};
use std::rc::Rc;

/// One change to stable storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Write {
    /// The server's term and vote (`None` for none), written together.
    TermAndVote { term: i64, vote: Option<NodeId> },
    /// An entry appended after the last one.
    Append(LogEntry),
    /// The entries from this index on are dropped.
    Truncate(i64),
    /// A snapshot stored, then the entries it covers dropped (§5.1, p. 51): those after its last one are kept when the
    /// log holds that entry, and the whole log is dropped otherwise (Figure 5.3).
    Install(Rc<Snapshot>),
}

/// What stable storage holds: a term, a vote, a snapshot, and the entries after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Image {
    pub term: i64,
    pub vote: Option<NodeId>,
    pub snapshot: Option<Rc<Snapshot>>,
    pub log: Vec<LogEntry>,
}

impl Image {
    pub fn snapshot_index(&self) -> i64 {
        self.snapshot
            .as_ref()
            .map_or(0, |snapshot| snapshot.index())
    }

    pub fn last_index(&self) -> i64 {
        self.snapshot_index() + self.log.len() as i64
    }

    /// Whether this storage holds the entry at `index` with `term`; the snapshot covers its indexes.
    pub fn holds(&self, index: i64, term: i64) -> bool {
        if index <= self.snapshot_index() {
            return true;
        }
        index <= self.last_index()
            && self.log[(index - self.snapshot_index() - 1) as usize].term() == term
    }

    /// This image with `writes` applied in order.
    pub fn after(&self, writes: &[Write]) -> Result<Image> {
        let mut image = self.clone();
        for write in writes {
            let offset = image.snapshot_index();
            match write {
                Write::TermAndVote { term, vote } => {
                    image.term = *term;
                    image.vote = *vote;
                }
                Write::Append(entry) => image.log.push(entry.clone()),
                Write::Truncate(from) => {
                    let size = image.log.len() as i64;
                    if *from <= offset || *from > offset + size {
                        return state(format!(
                            "No entries from {from} in a log holding {}..{}",
                            offset + 1,
                            offset + size
                        ));
                    }
                    image.log.truncate((from - offset - 1) as usize);
                }
                Write::Install(stored) => {
                    if stored.index() <= offset {
                        return state(format!(
                            "Snapshot at {} behind the one at {offset}",
                            stored.index()
                        ));
                    }
                    let at = stored.index() - offset;
                    if at <= image.log.len() as i64
                        && image.log[(at - 1) as usize].term() == stored.term()
                    {
                        image.log.drain(..at as usize);
                    } else {
                        image.log.clear();
                    }
                    image.snapshot = Some(Rc::clone(stored));
                }
            }
        }
        Ok(image)
    }

    /// For error messages: the term, the vote, and the log's span, without the entries.
    fn summary(&self) -> String {
        format!(
            "term {}, vote {}, entries {}..{}{}",
            self.term,
            Named(self.vote),
            self.snapshot_index() + 1,
            self.last_index(),
            if self.snapshot.is_none() {
                String::new()
            } else {
                format!(" after a snapshot at {}", self.snapshot_index())
            }
        )
    }
}

/// The disk: the durable image and the writes made since the last sync.
#[derive(Debug)]
pub(crate) struct Disk {
    synced: Image,
    pending: Vec<Write>,
}

impl Disk {
    /// A disk holding `initial`, all of it durable.
    pub fn new(initial: Image) -> Disk {
        Disk {
            synced: initial,
            pending: Vec::new(),
        }
    }

    /// Records a write; true when it is the first since the last sync, so a sync must start.
    pub fn write(&mut self, write: Write) -> bool {
        self.pending.push(write);
        self.pending.len() == 1
    }

    /// Whether some write is not durable yet.
    pub fn dirty(&self) -> bool {
        !self.pending.is_empty()
    }

    /// How many writes are not durable yet.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// What a crash now would leave with no unsynced write kept.
    pub fn synced(&self) -> &Image {
        &self.synced
    }

    /// Makes every write durable. `current` is the server's state in memory, which the writes must describe exactly:
    /// a change made without a write fails here, explicitly.
    pub fn sync(&mut self, current: &Image) -> Result<()> {
        let written = self.synced.after(&self.pending)?;
        if written != *current {
            return state(format!(
                "Stable storage would hold {} but the server holds {}: a durable change was made without a write",
                written.summary(),
                current.summary()
            ));
        }
        self.synced = written;
        self.pending.clear();
        Ok(())
    }

    /// After a crash: the durable state with the first `kept` unsynced writes; the others are lost.
    pub fn restore(&mut self, kept: usize) -> Result<&Image> {
        if kept > self.pending.len() {
            return argument(format!(
                "Keep 0 to {} unsynced writes, not {kept}",
                self.pending.len()
            ));
        }
        self.synced = self.synced.after(&self.pending[..kept])?;
        self.pending.clear();
        Ok(&self.synced)
    }
}

//! A server's state machine at a log index (ADR-0020; Ongaro 2014, §5.1), as Java's `Snapshot` keeps it: the value
//! of each key, each client's executed sequence numbers (ADR-0016), how many commands it had executed, and the term
//! of the entry at its index, which anchors the log after it. The membership (ADR-0021) and the time of the entry at
//! the index (ADR-0024) are kept for the milestones that port them; without them a snapshot prints exactly as Java's.
//! Floors (ADR-0022) and registered sessions (ADR-0023) come with their milestones (ADR-0041); a snapshot without
//! them prints as Java's does.

use super::values::Membership;
use crate::core::NodeId;
use crate::error::{argument, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    index: i64,
    term: i64,
    values: BTreeMap<String, String>,
    sessions: BTreeMap<NodeId, BTreeSet<i64>>,
    executed: i64,
    membership: Option<Membership>,
    time: i64,
}

impl Snapshot {
    /// Java's compact constructor: the same checks in the same order.
    pub fn new(
        index: i64,
        term: i64,
        values: BTreeMap<String, String>,
        sessions: BTreeMap<NodeId, BTreeSet<i64>>,
        executed: i64,
        membership: Option<Membership>,
        time: i64,
    ) -> Result<Snapshot> {
        if index < 1 || term < 1 {
            return argument("A snapshot covers at least one entry, of a term >= 1");
        }
        if time < 0 {
            return argument("A snapshot's time is non-negative");
        }
        if executed < 0 || executed > index {
            return argument(format!(
                "A snapshot executed between 0 and {index} commands, not {executed}"
            ));
        }
        Ok(Snapshot {
            index,
            term,
            values,
            sessions,
            executed,
            membership,
            time,
        })
    }

    pub fn index(&self) -> i64 {
        self.index
    }

    pub fn term(&self) -> i64 {
        self.term
    }

    pub fn values(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    pub fn sessions(&self) -> &BTreeMap<NodeId, BTreeSet<i64>> {
        &self.sessions
    }

    pub fn executed(&self) -> i64 {
        self.executed
    }

    pub fn membership(&self) -> Option<&Membership> {
        self.membership.as_ref()
    }

    pub fn time(&self) -> i64 {
        self.time
    }

    /// ADR-0034: the records a snapshot carries, which a link's bandwidth limits: each key's value and each client's
    /// session. The header (index, term, executed count, membership, time) is not a record.
    pub fn records(&self) -> i64 {
        (self.values.len() + self.sessions.len()) as i64
    }
}

/// Sequence numbers as ranges, for example `1-12,14`.
pub fn ranges(sequences: &BTreeSet<i64>) -> String {
    let sorted: Vec<i64> = sequences.iter().copied().collect();
    let mut parts = Vec::new();
    let mut start = 0;
    for i in 1..=sorted.len() {
        if i == sorted.len() || sorted[i] != sorted[i - 1] + 1 {
            let (from, to) = (sorted[start], sorted[i - 1]);
            parts.push(if from == to {
                from.to_string()
            } else {
                format!("{from}-{to}")
            });
            start = i;
        }
    }
    parts.join(",")
}

/// Java's `toString`: sessions as ranges, `{n6:1-12,14}`; the membership and time only when set.
impl fmt::Display for Snapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let values: Vec<String> = self
            .values
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        let sessions: Vec<String> = self
            .sessions
            .iter()
            .map(|(client, numbers)| format!("{client}:{}", ranges(numbers)))
            .collect();
        write!(
            f,
            "Snapshot[index={}, term={}, values={{{}}}, sessions={{{}}}, executed={}",
            self.index,
            self.term,
            values.join(", "),
            sessions.join(", "),
            self.executed
        )?;
        if let Some(membership) = &self.membership {
            write!(f, ", membership={membership}")?;
        }
        if self.time != 0 {
            write!(f, ", time={}", self.time)?;
        }
        f.write_str("]")
    }
}

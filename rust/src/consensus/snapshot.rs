//! A server's state machine at a log index (ADR-0020; Ongaro 2014, §5.1), as Java's `Snapshot` keeps it: the value
//! of each key, each client's executed sequence numbers (ADR-0016), how many commands it had executed, and the term
//! of the entry at its index, which anchors the log after it. The membership (ADR-0021) and the time of the entry at
//! the index (ADR-0024) are kept for the milestones that port them; without them a snapshot prints exactly as Java's.
//! Since ADR-0022 it keeps each session's floor too: every number below it counts as executed, and the session keeps
//! only numbers at or above it. Since ADR-0023 it keeps the registered sessions open at its index too; a snapshot
//! without them prints as before.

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
    floors: BTreeMap<NodeId, i64>,
    registered: BTreeMap<i64, RegisteredSession>,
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
            floors: BTreeMap::new(),
            registered: BTreeMap::new(),
            executed,
            membership,
            time,
        })
    }

    /// This snapshot with the sessions' floors (ADR-0022), checked as Java's constructor checks them, after the
    /// checks [`Snapshot::new`] makes.
    pub fn with_floors(mut self, floors: BTreeMap<NodeId, i64>) -> Result<Snapshot> {
        for (client, floor) in &floors {
            let kept = self.sessions.get(client);
            if *floor < 1
                || kept
                    .and_then(|kept| kept.first())
                    .is_some_and(|first| first < floor)
            {
                let kept = match kept {
                    None => "null".to_string(),
                    Some(kept) => {
                        let numbers: Vec<String> = kept.iter().map(i64::to_string).collect();
                        format!("[{}]", numbers.join(", "))
                    }
                };
                return argument(format!(
                    "A floor is at least 1, and a session keeps no number below it: {client} has floor {floor} \
                     and {kept}"
                ));
            }
        }
        self.floors = floors;
        Ok(self)
    }

    /// This snapshot with the registered sessions open at its index (ADR-0023), checked as Java's constructor
    /// checks them, after the floors.
    pub fn with_registered(
        mut self,
        registered: BTreeMap<i64, RegisteredSession>,
    ) -> Result<Snapshot> {
        for (id, session) in &registered {
            if *id < 1 || *id > self.index {
                return argument(format!(
                    "A registered session is named by an index the snapshot covers, not {id}"
                ));
            }
            let latest = session.last_index();
            if latest < *id || latest > self.index {
                return argument(format!(
                    "A session's latest entry lies between its registration and the snapshot's index (ADR-0030), \
                     not at {latest}"
                ));
            }
        }
        self.registered = registered;
        Ok(self)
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

    /// Each session's floor, for the sessions that have one (ADR-0022).
    pub fn floors(&self) -> &BTreeMap<NodeId, i64> {
        &self.floors
    }

    /// The clients with a session or a floor.
    pub fn clients(&self) -> BTreeSet<NodeId> {
        self.sessions
            .keys()
            .chain(self.floors.keys())
            .copied()
            .collect()
    }

    /// The registered sessions open at the snapshot's index (ADR-0023).
    pub fn registered(&self) -> &BTreeMap<i64, RegisteredSession> {
        &self.registered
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
    /// session, a floor included, and each registered session. The header (index, term, executed count, membership,
    /// time) is not a record.
    pub fn records(&self) -> i64 {
        (self.values.len() + self.clients().len() + self.registered.len()) as i64
    }

    /// ADR-0034 (Ongaro 2014, Figure 5.3, chunks): this snapshot with only its records from `from` (inclusive) to
    /// `to` (exclusive), counted in the order of [`Snapshot::records`]: the keys in order, then the clients'
    /// sessions by client (a client's numbers and floor together), then the registered sessions by identifier. The
    /// header stays.
    pub fn slice(&self, from: i64, to: i64) -> Result<Snapshot> {
        if from < 0 || to < from || to > self.records() {
            return argument(format!(
                "A slice of records {from}..{to} of a snapshot of {}",
                self.records()
            ));
        }
        let kept = |position: i64| position >= from && position < to;
        let mut part = Snapshot {
            values: BTreeMap::new(),
            sessions: BTreeMap::new(),
            floors: BTreeMap::new(),
            registered: BTreeMap::new(),
            ..self.clone()
        };
        let mut position = 0;
        for (key, value) in &self.values {
            if kept(position) {
                part.values.insert(key.clone(), value.clone());
            }
            position += 1;
        }
        for client in self.clients() {
            if kept(position) {
                if let Some(sequences) = self.sessions.get(&client) {
                    part.sessions.insert(client, sequences.clone());
                }
                if let Some(&floor) = self.floors.get(&client) {
                    part.floors.insert(client, floor);
                }
            }
            position += 1;
        }
        for (&id, session) in &self.registered {
            if kept(position) {
                part.registered.insert(id, session.clone());
            }
            position += 1;
        }
        Ok(part)
    }

    /// ADR-0034: this part of a snapshot followed by `next`, a part of the same snapshot (the same header) whose
    /// records are all new to this one; the follower assembles a chunked snapshot this way. Another header, or a
    /// record already held, is refused.
    pub fn append(&self, next: &Snapshot) -> Result<Snapshot> {
        if next.index != self.index
            || next.term != self.term
            || next.executed != self.executed
            || next.membership != self.membership
            || next.time != self.time
        {
            return argument(format!("A part of another snapshot: {next} after {self}"));
        }
        let mine = self.clients();
        let overlaps = next.values.keys().any(|key| self.values.contains_key(key))
            || next.clients().iter().any(|client| mine.contains(client))
            || next
                .registered
                .keys()
                .any(|id| self.registered.contains_key(id));
        if overlaps {
            return argument(format!(
                "Parts of a snapshot share no record: {next} after {self}"
            ));
        }
        let mut joined = self.clone();
        joined.values.extend(next.values.clone());
        joined.sessions.extend(next.sessions.clone());
        joined.floors.extend(next.floors.clone());
        joined.registered.extend(next.registered.clone());
        Ok(joined)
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

/// Java's `toString`: sessions as ranges after their floors, `{n6:<5,5-7}`; the membership and time only when set.
impl fmt::Display for Snapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let values: Vec<String> = self
            .values
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        let sessions: Vec<String> = self
            .clients()
            .iter()
            .map(|client| {
                let mut parts = Vec::new();
                if let Some(floor) = self.floors.get(client) {
                    parts.push(format!("<{floor}"));
                }
                if let Some(kept) = self.sessions.get(client).filter(|kept| !kept.is_empty()) {
                    parts.push(ranges(kept));
                }
                format!("{client}:{}", parts.join(","))
            })
            .collect();
        write!(
            f,
            "Snapshot[index={}, term={}, values={{{}}}, sessions={{{}}}",
            self.index,
            self.term,
            values.join(", "),
            sessions.join(", ")
        )?;
        if !self.registered.is_empty() {
            let registered: Vec<String> = self
                .registered
                .iter()
                .map(|(id, session)| format!("{id}={session}"))
                .collect();
            write!(f, ", registered={{{}}}", registered.join(", "))?;
        }
        write!(f, ", executed={}", self.executed)?;
        if let Some(membership) = &self.membership {
            write!(f, ", membership={membership}")?;
        }
        if self.time != 0 {
            write!(f, ", time={}", self.time)?;
        }
        f.write_str("]")
    }
}

/// A registered client's session as a snapshot keeps it (ADR-0023): its client, the number its registration carried
/// (ADR-0030), the sequence numbers it executed at or above its `floor` (0 for none, ADR-0022), its last activity, the
/// time of the latest entry applied in it (0 without a session timeout), and that entry's index (ADR-0030). Printed as
/// `n7#4:<3,3-5@119 last=12`: the registration, then the floor and the time only when set, and the latest index last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredSession {
    client: NodeId,
    registration: i64,
    executed: BTreeSet<i64>,
    floor: i64,
    last_active: i64,
    last_index: i64,
}

impl RegisteredSession {
    /// Java's compact constructor: the same checks in the same order.
    pub fn new(
        client: NodeId,
        registration: i64,
        executed: BTreeSet<i64>,
        floor: i64,
        last_active: i64,
        last_index: i64,
    ) -> Result<RegisteredSession> {
        if registration < 1 {
            return argument(format!(
                "A registration's number is at least 1, not {registration}"
            ));
        }
        if floor < 0 || last_active < 0 {
            return argument("A floor and a last activity are 0 (none) or positive");
        }
        if last_index < 1 {
            return argument(format!(
                "A session's latest entry has an index of at least 1, not {last_index}"
            ));
        }
        if executed.first().is_some_and(|first| *first < floor.max(1)) {
            let numbers: Vec<String> = executed.iter().map(i64::to_string).collect();
            return argument(format!(
                "A session keeps numbers from 1, and none below its floor {floor}: [{}]",
                numbers.join(", ")
            ));
        }
        Ok(RegisteredSession {
            client,
            registration,
            executed,
            floor,
            last_active,
            last_index,
        })
    }

    pub fn client(&self) -> NodeId {
        self.client
    }

    pub fn registration(&self) -> i64 {
        self.registration
    }

    pub fn executed(&self) -> &BTreeSet<i64> {
        &self.executed
    }

    pub fn floor(&self) -> i64 {
        self.floor
    }

    pub fn last_active(&self) -> i64 {
        self.last_active
    }

    pub fn last_index(&self) -> i64 {
        self.last_index
    }
}

impl fmt::Display for RegisteredSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if self.floor > 0 {
            parts.push(format!("<{}", self.floor));
        }
        if !self.executed.is_empty() {
            parts.push(ranges(&self.executed));
        }
        write!(
            f,
            "{}#{}:{}",
            self.client,
            self.registration,
            parts.join(",")
        )?;
        if self.last_active != 0 {
            write!(f, "@{}", self.last_active)?;
        }
        write!(f, " last={}", self.last_index)
    }
}

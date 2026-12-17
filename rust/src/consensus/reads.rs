//! Judges every answered read of a trace (ADR-0018), for the monitor and the demo alike, as Java's `Reads` does. Feed
//! it the trace's events in order. A read is *stale* when it was served at an index below the first execution of a
//! write whose client observed its completion at a tick before the read was first sent. Its value is checked against
//! the executed commands up to its index.
//!
//! Since ADR-0036 it also records, for each query a client sends, what that client had seen by then, in trace order:
//! the highest first execution among its own writes whose success it had observed, and the highest index of the
//! answers to its reads it had observed. A read is judged against what its client had seen when it sent the query
//! whose answer completed it: it *missed its own write* when it was served below the first, and *went backward* when
//! it was served below the second.

use super::values::{value_of, QueryAnswered, Raft, RaftBody, RaftNote};
use crate::core::{NodeId, SimTime};
use crate::network::TraceEvent;
use std::collections::BTreeMap;

/// ADR-0036: what a client had seen when it sent a query: the highest first execution among its own writes whose
/// success it had observed (`own_write`), the highest index of its answered reads it had observed (`answered`), and
/// whether the query carried the index its client had seen (`tracked`). All 0 and false for a read whose query the
/// trace does not show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Before {
    pub own_write: i64,
    pub answered: i64,
    pub tracked: bool,
}

/// One answered read: when and by which client it was answered, what it saw, the value the executed log gives the
/// key at its index, the highest write index acknowledged before it began (0 if none), and since ADR-0036 what its
/// client had seen when it sent the query that was answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOutcome {
    pub answered_at: SimTime,
    pub client: NodeId,
    pub read: QueryAnswered,
    pub expected: Option<String>,
    pub acknowledged_index: i64,
    pub before: Before,
}

impl ReadOutcome {
    /// True when the read missed a write acknowledged before it began.
    pub fn stale(&self) -> bool {
        self.read.index < self.acknowledged_index
    }

    /// ADR-0036: true when the read was served below a write of its own client whose success the client had heard
    /// before it sent the query that was answered.
    pub fn missed_own_write(&self) -> bool {
        self.read.index < self.before.own_write
    }

    /// ADR-0036: true when the read was served below the index of an answer its client had heard before it sent the
    /// query that was answered: the client saw the state go back.
    pub fn went_backward(&self) -> bool {
        self.read.index < self.before.answered
    }

    /// True when the value equals the key's value in the executed log at the read's index.
    pub fn value_matches(&self) -> bool {
        self.read.value == self.expected
    }

    /// Ticks from the first query to the answer.
    pub fn ticks(&self) -> i64 {
        self.answered_at.ticks() as i64 - self.read.invoked_at
    }
}

#[derive(Debug, Default)]
pub struct Reads {
    /// The command executed at each index, as first observed; ignored duplicates are absent.
    executed: BTreeMap<i64, String>,
    /// The lowest index at which each client's command was executed.
    first_execution: BTreeMap<(NodeId, String), i64>,
    /// For each tick with a write acknowledgement, the highest such write index up to then.
    acknowledged: BTreeMap<u64, i64>,
    /// ADR-0036: per client, the highest first execution among its writes whose success it observed so far.
    own_writes: BTreeMap<NodeId, i64>,
    /// ADR-0036: per client, the highest index of the answers to its reads it observed so far.
    own_answers: BTreeMap<NodeId, i64>,
    /// ADR-0036: per client and query sequence number, what the client had seen when it sent the query.
    queries: BTreeMap<NodeId, BTreeMap<i64, Before>>,
    /// ADR-0036: per client, the sequence number of the latest answered query delivered to it.
    delivered: BTreeMap<NodeId, i64>,
}

impl Reads {
    /// Every answered read of the trace, in order.
    pub fn of(trace: &[TraceEvent<Raft>]) -> Vec<ReadOutcome> {
        let mut reads = Reads::default();
        trace
            .iter()
            .filter_map(|event| reads.accept(event))
            .collect()
    }

    /// Takes the next event; returns the outcome if it is an answered read.
    pub fn accept(&mut self, event: &TraceEvent<Raft>) -> Option<ReadOutcome> {
        let (time, node, note) = match event {
            TraceEvent::Observed(time, node, note) => (time, node, note),
            TraceEvent::Sent(_, message) => {
                if let RaftBody::ClientQuery { sequence, seen, .. } = message.body() {
                    let client = message.source();
                    let before = Before {
                        own_write: self.own_writes.get(&client).copied().unwrap_or(0),
                        answered: self.own_answers.get(&client).copied().unwrap_or(0),
                        tracked: seen.is_some(),
                    };
                    self.queries
                        .entry(client)
                        .or_default()
                        .insert(*sequence, before);
                }
                return None;
            }
            TraceEvent::Delivered(_, message) => {
                if let RaftBody::QueryReply {
                    sequence,
                    answered: true,
                    ..
                } = message.body()
                {
                    self.delivered.insert(message.destination(), *sequence);
                }
                return None;
            }
            _ => return None,
        };
        match note {
            RaftNote::Applied {
                index,
                command,
                request,
                duplicate: false,
                expired: false,
                ..
            } => {
                self.executed
                    .entry(*index)
                    .or_insert_with(|| command.clone());
                if let Some(request) = request {
                    self.first_execution
                        .entry((request.client(), command.clone()))
                        .and_modify(|first| *first = (*first).min(*index))
                        .or_insert(*index);
                }
            }
            RaftNote::CommandCompleted { command, .. } => {
                if let Some(&index) = self.first_execution.get(&(*node, command.clone())) {
                    let highest = index.max(self.latest_acknowledged_before(time.ticks() + 1));
                    self.acknowledged.insert(time.ticks(), highest);
                    let own = self.own_writes.entry(*node).or_insert(index);
                    *own = (*own).max(index);
                }
            }
            RaftNote::QueryAnswered(read) => {
                let expected = value_of(
                    self.executed
                        .range(..=read.index)
                        .map(|(_, command)| command.as_str()),
                    &read.key,
                );
                let outcome = ReadOutcome {
                    answered_at: *time,
                    client: *node,
                    read: read.clone(),
                    expected,
                    acknowledged_index: self
                        .latest_acknowledged_before(read.invoked_at.max(0) as u64),
                    before: self.before(*node),
                };
                let answered = self.own_answers.entry(*node).or_insert(read.index);
                *answered = (*answered).max(read.index);
                return Some(outcome);
            }
            _ => {}
        }
        None
    }

    /// ADR-0036: what `client` had seen when it sent the query whose answer was just delivered to it.
    fn before(&mut self, client: NodeId) -> Before {
        let Some(sequence) = self.delivered.remove(&client) else {
            return Before::default();
        };
        self.queries
            .get(&client)
            .and_then(|sent| sent.get(&sequence))
            .copied()
            .unwrap_or_default()
    }

    /// The highest write index acknowledged at a tick before `tick`, or 0.
    fn latest_acknowledged_before(&self, tick: u64) -> i64 {
        self.acknowledged
            .range(..tick)
            .next_back()
            .map_or(0, |(_, &index)| index)
    }
}

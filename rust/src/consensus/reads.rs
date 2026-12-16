//! Judges every answered read of a trace (ADR-0018), for the monitor and the demo alike, as Java's `Reads` does. Feed
//! it the trace's events in order. A read is *stale* when it was served at an index below the first execution of a
//! write whose client observed its completion at a tick before the read was first sent. Its value is checked against
//! the executed commands up to its index. What a client had seen when it sent a query (ADR-0036) comes with that
//! milestone (ADR-0041).

use super::values::{value_of, QueryAnswered, Raft, RaftNote};
use crate::core::{NodeId, SimTime};
use crate::network::TraceEvent;
use std::collections::BTreeMap;

/// One answered read: when and by which client it was answered, what it saw, the value the executed log gives the
/// key at its index, and the highest write index acknowledged before it began (0 if none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOutcome {
    pub answered_at: SimTime,
    pub client: NodeId,
    pub read: QueryAnswered,
    pub expected: Option<String>,
    pub acknowledged_index: i64,
}

impl ReadOutcome {
    /// True when the read missed a write acknowledged before it began.
    pub fn stale(&self) -> bool {
        self.read.index < self.acknowledged_index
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
        let TraceEvent::Observed(time, node, note) = event else {
            return None;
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
                }
            }
            RaftNote::QueryAnswered(read) => {
                let expected = value_of(
                    self.executed
                        .range(..=read.index)
                        .map(|(_, command)| command.as_str()),
                    &read.key,
                );
                return Some(ReadOutcome {
                    answered_at: *time,
                    client: *node,
                    read: read.clone(),
                    expected,
                    acknowledged_index: self
                        .latest_acknowledged_before(read.invoked_at.max(0) as u64),
                });
            }
            _ => {}
        }
        None
    }

    /// The highest write index acknowledged at a tick before `tick`, or 0.
    fn latest_acknowledged_before(&self, tick: u64) -> i64 {
        self.acknowledged
            .range(..tick)
            .next_back()
            .map_or(0, |(_, &index)| index)
    }
}

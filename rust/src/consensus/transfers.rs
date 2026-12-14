//! A trace monitor for leadership transfers (ADR-0019), ported from Java's `Transfers`: each transfer a leader
//! started, how it ended, and when. Evidence about one run, read from its notes.

use super::values::{Raft, RaftNote, Role};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::TraceEvent;
use std::fmt;

/// How a transfer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferResult {
    /// The first leader of a later term was the target, before any abort.
    Completed,
    /// The leader aborted it after the transfer timeout.
    Aborted,
    /// Another node led a later term first, or nothing decided it before the trace ended.
    Failed,
}

impl fmt::Display for TransferResult {
    /// Java's enum name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TransferResult::Completed => "COMPLETED",
            TransferResult::Aborted => "ABORTED",
            TransferResult::Failed => "FAILED",
        })
    }
}

/// One transfer: who started it, when, in which term and to whom; its result; and when the result became known,
/// or none for a transfer the trace left undecided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferOutcome {
    pub started_at: SimTime,
    pub leader: NodeId,
    pub term: i64,
    pub target: NodeId,
    pub result: TransferResult,
    pub ended_at: Option<SimTime>,
}

impl TransferOutcome {
    /// Ticks from the start until the result was known; only for a decided transfer.
    pub fn ticks(&self) -> Result<u64> {
        match self.ended_at {
            Some(end) => Ok(end.ticks() - self.started_at.ticks()),
            None => crate::error::state("An undecided transfer has no duration"),
        }
    }

    fn decide(&mut self, result: TransferResult, at: SimTime) {
        self.result = result;
        self.ended_at = Some(at);
    }
}

/// Every transfer of the trace, in the order they started.
pub fn transfers(trace: &[TraceEvent<Raft>]) -> Result<Vec<TransferOutcome>> {
    let mut outcomes: Vec<TransferOutcome> = Vec::new();
    // The positions in outcomes of the transfers not decided yet, in the order they started.
    let mut open: Vec<usize> = Vec::new();
    for event in trace {
        match event {
            TraceEvent::Observed(time, node, RaftNote::TransferStarted { term, target }) => {
                open.push(outcomes.len());
                outcomes.push(TransferOutcome {
                    started_at: *time,
                    leader: *node,
                    term: *term,
                    target: *target,
                    result: TransferResult::Failed,
                    ended_at: None,
                });
            }
            TraceEvent::Observed(time, node, RaftNote::TransferAborted { term, .. }) => {
                // A term has one leader, so the term names the transfer. A cut-off leader may abort after a later
                // leader was already observed; the transfer then stays decided, since that came first.
                if let Some(slot) = open.iter().position(|&index| outcomes[index].term == *term) {
                    let index = open.remove(slot);
                    outcomes[index].decide(TransferResult::Aborted, *time);
                } else if outcomes.iter().all(|outcome| outcome.term != *term) {
                    return argument(format!("{node} aborted a transfer it never started"));
                }
            }
            TraceEvent::Observed(time, node, RaftNote::State(state))
                if state.role == Role::Leader =>
            {
                open.retain(|&index| {
                    let outcome = &mut outcomes[index];
                    if state.term > outcome.term {
                        let result = if *node == outcome.target {
                            TransferResult::Completed
                        } else {
                            TransferResult::Failed
                        };
                        outcome.decide(result, *time);
                        false
                    } else {
                        true
                    }
                });
            }
            _ => {}
        }
    }
    Ok(outcomes)
}

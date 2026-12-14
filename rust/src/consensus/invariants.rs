//! Raft invariants over a trace (ADR-0008, ADR-0009), as Java's `RaftInvariants` checks them: evidence about one
//! observed run, not a proof for all runs. The port checks what the notes it has can show: election safety, term
//! monotonicity, vote discipline, leader legitimacy, pre-vote keeps the term, one leadership per term,
//! state-machine safety, and apply order over the trace; log matching and leader completeness over the final logs;
//! and equal state machines at equal applied indexes. The checks of notes the port does not make yet (transfers,
//! configuration entries, snapshots, sessions, reads, disks) come with the milestones that add those notes.

use super::values::{LogEntry, Membership, Raft, RaftNote, RaftState, Role};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::TraceEvent;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Violations in observation order for servers starting from `bootstraps`, every server's bootstrap membership
/// (ADR-0021); empty when every check passes.
pub fn violations(
    trace: &[TraceEvent<Raft>],
    bootstraps: &BTreeMap<NodeId, Membership>,
) -> Result<Vec<String>> {
    if bootstraps.is_empty() {
        return argument("Bootstrap memberships for at least one server");
    }
    let mut checker = TraceChecker {
        memberships: bootstraps.clone(),
        ..TraceChecker::default()
    };
    for event in trace {
        match event {
            TraceEvent::Observed(time, node, RaftNote::State(state)) => {
                checker.on_state(*time, *node, state)?
            }
            TraceEvent::Observed(
                time,
                node,
                RaftNote::Applied {
                    index,
                    term,
                    command,
                },
            ) => checker.on_applied(
                *time,
                *node,
                *index,
                LogEntry::new(*term, command.as_str())?,
            ),
            TraceEvent::Recovered(_, node) => checker.on_recovered(*node),
            _ => {}
        }
    }
    Ok(checker.errors)
}

/// Log matching and leader completeness over the final durable logs, for a cluster that started with the members
/// of `bootstrap`; `offsets` gives each node's snapshot index (0 for every node until snapshots come).
pub fn log_violations(
    final_logs: &BTreeMap<NodeId, Vec<LogEntry>>,
    offsets: &BTreeMap<NodeId, i64>,
    bootstrap: &Membership,
    trace: &[TraceEvent<Raft>],
) -> Result<Vec<String>> {
    if !offsets.keys().eq(final_logs.keys()) {
        return argument(format!(
            "Offsets for {} but logs for {}",
            nodes(offsets.keys()),
            nodes(final_logs.keys())
        ));
    }
    let committed = committed_membership(trace, bootstrap);
    if !committed
        .members()
        .iter()
        .all(|member| final_logs.contains_key(member))
    {
        return argument(format!("No final log for every member of {committed}"));
    }
    let mut errors = Vec::new();
    let ids: Vec<NodeId> = final_logs.keys().copied().collect();
    for (i, &first) in ids.iter().enumerate() {
        for &second in &ids[i + 1..] {
            check_matching(
                first,
                &final_logs[&first],
                offsets[&first],
                second,
                &final_logs[&second],
                offsets[&second],
                &mut errors,
            );
        }
    }
    let last_leader = leaders(trace).into_iter().next_back();
    if let Some((_, leader)) = last_leader {
        if !final_logs.contains_key(&leader) {
            return argument(format!("No final log for leader {leader}"));
        }
    }
    for (index, entry) in applied_entries(trace)? {
        let storing: Vec<NodeId> = ids
            .iter()
            .copied()
            .filter(|node| holds(&final_logs[node], offsets[node], index, &entry))
            .collect();
        if !committed.is_majority(&storing) {
            let stored = storing
                .iter()
                .filter(|&&node| committed.contains(node))
                .count();
            errors.push(format!(
                "applied entry {index} {entry} is stored on only {stored} of {} logs",
                committed.size()
            ));
        }
        if let Some((term, leader)) = last_leader {
            if !holds(&final_logs[&leader], offsets[&leader], index, &entry) {
                errors.push(format!(
                    "applied entry {index} {entry} is missing from the log of {leader}, leader of term {term}"
                ));
            }
        }
    }
    Ok(errors)
}

/// ADR-0034: a server's state machine as the final-state check compares it. Sessions come with ADR-0016's
/// milestone; until then they print empty, as Java prints a server's that saw no client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedState {
    pub values: BTreeMap<String, String>,
    pub executed: i64,
}

impl fmt::Display for AppliedState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let values: Vec<String> = self
            .values
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        write!(
            f,
            "AppliedState[values={{{}}}, sessions={{}}, floors={{}}, registered={{}}, executed={}]",
            values.join(", "),
            self.executed
        )
    }
}

/// ADR-0034: one violation for each server whose state differs from that of the first server, in node order, that
/// applied through the same index.
pub fn state_violations(
    applied: &BTreeMap<NodeId, i64>,
    states: &BTreeMap<NodeId, AppliedState>,
) -> Result<Vec<String>> {
    if !applied.keys().eq(states.keys()) {
        return argument(format!(
            "Applied indexes for {} but states for {}",
            nodes(applied.keys()),
            nodes(states.keys())
        ));
    }
    let mut errors = Vec::new();
    let mut first: BTreeMap<i64, NodeId> = BTreeMap::new();
    for (&node, &index) in applied {
        match first.get(&index) {
            None => {
                first.insert(index, node);
            }
            Some(&reference) if states[&reference] != states[&node] => errors.push(format!(
                "{node} applied through index {index} like {reference} but holds the state {} where {reference} \
                 holds {}",
                states[&node], states[&reference]
            )),
            Some(_) => {}
        }
    }
    Ok(errors)
}

/// The first observed leader of each term, in term order.
pub fn leaders(trace: &[TraceEvent<Raft>]) -> BTreeMap<i64, NodeId> {
    let mut leaders = BTreeMap::new();
    for event in trace {
        if let TraceEvent::Observed(_, node, RaftNote::State(state)) = event {
            if state.role == Role::Leader {
                leaders.entry(state.term).or_insert(*node);
            }
        }
    }
    leaders
}

/// The membership of the configuration entry at the highest index applied anywhere, else `bootstrap` (ADR-0021).
/// No entry carries a membership until membership changes are ported, so it is `bootstrap`.
pub fn committed_membership(_trace: &[TraceEvent<Raft>], bootstrap: &Membership) -> Membership {
    bootstrap.clone()
}

/// The first entry applied at each index anywhere in the trace.
fn applied_entries(trace: &[TraceEvent<Raft>]) -> Result<BTreeMap<i64, LogEntry>> {
    let mut applied = BTreeMap::new();
    for event in trace {
        if let TraceEvent::Observed(
            _,
            _,
            RaftNote::Applied {
                index,
                term,
                command,
            },
        ) = event
        {
            if !applied.contains_key(index) {
                applied.insert(*index, LogEntry::new(*term, command.as_str())?);
            }
        }
    }
    Ok(applied)
}

/// Among the indexes both logs keep, the highest where they hold the same term must head identical entries from
/// the first index both keep.
fn check_matching(
    first: NodeId,
    first_log: &[LogEntry],
    first_offset: i64,
    second: NodeId,
    second_log: &[LogEntry],
    second_offset: i64,
    errors: &mut Vec<String>,
) {
    let from = first_offset.max(second_offset) + 1;
    let mut index =
        (first_offset + first_log.len() as i64).min(second_offset + second_log.len() as i64);
    while index >= from {
        if entry(first_log, first_offset, index).term()
            == entry(second_log, second_offset, index).term()
        {
            for earlier in from..=index {
                if entry(first_log, first_offset, earlier)
                    != entry(second_log, second_offset, earlier)
                {
                    errors.push(format!(
                        "logs of {first} and {second} have the same term at index {index} but different entries \
                         up to it"
                    ));
                    return;
                }
            }
            return;
        }
        index -= 1;
    }
}

/// The entry at absolute `index` of a log that starts after `offset`.
fn entry(log: &[LogEntry], offset: i64, index: i64) -> &LogEntry {
    &log[(index - offset - 1) as usize]
}

/// Whether the log holds `entry` at `index`; an index its snapshot covers counts as held.
fn holds(log: &[LogEntry], offset: i64, index: i64, wanted: &LogEntry) -> bool {
    index <= offset || (index <= offset + log.len() as i64 && entry(log, offset, index) == wanted)
}

/// Java's `Set.toString` for node ids: `[n1, n2]`.
fn nodes<'a>(ids: impl Iterator<Item = &'a NodeId>) -> String {
    let names: Vec<String> = ids.map(NodeId::to_string).collect();
    format!("[{}]", names.join(", "))
}

/// What the trace has shown so far, and the violations found in it.
#[derive(Default)]
struct TraceChecker {
    /// Each server's latest membership (ADR-0021).
    memberships: BTreeMap<NodeId, Membership>,
    errors: Vec<String>,
    leaders: BTreeMap<i64, NodeId>,
    last_term: BTreeMap<NodeId, i64>,
    /// Each node's last observed role, kept across a crash so a recovery shows leadership ending.
    last_role: BTreeMap<NodeId, Role>,
    /// For each node, the terms in which its leadership has already ended.
    leaderships_ended: BTreeMap<NodeId, BTreeSet<i64>>,
    votes: BTreeMap<i64, BTreeMap<NodeId, NodeId>>,
    applied: BTreeMap<i64, LogEntry>,
    next_apply: BTreeMap<NodeId, i64>,
}

impl TraceChecker {
    fn membership_of(&self, node: NodeId) -> Result<&Membership> {
        match self.memberships.get(&node) {
            Some(membership) => Ok(membership),
            None => argument(format!("No bootstrap membership for {node}")),
        }
    }

    fn on_state(&mut self, time: SimTime, node: NodeId, state: &RaftState) -> Result<()> {
        let at = at(time, node);
        let previous_term = self.last_term.insert(node, state.term);
        let previous_role = self.last_role.insert(node, state.role);
        let ended = self.leaderships_ended.entry(node).or_default();
        if previous_role == Some(Role::Leader) && state.role != Role::Leader {
            ended.insert(previous_term.expect("a node observed leading has a term"));
        }
        if state.role == Role::Leader && ended.contains(&state.term) {
            self.errors.push(format!(
                "{at}leads term {} again after its leadership of that term ended",
                state.term
            ));
        }
        if let Some(previous) = previous_term {
            if state.term < previous {
                self.errors.push(format!(
                    "{at}term decreased from {previous} to {}",
                    state.term
                ));
            }
        }
        if state.role == Role::PreCandidate && previous_term != Some(state.term) {
            self.errors.push(format!(
                "{at}became a pre-candidate in term {}{}",
                state.term,
                match previous_term {
                    None => " without an earlier state".to_string(),
                    Some(previous) => format!(" after term {previous}"),
                }
            ));
        }
        let votes_in_term = self.votes.entry(state.term).or_default();
        if let Some(voted_for) = state.voted_for {
            let earlier = *votes_in_term.entry(node).or_insert(voted_for);
            if earlier != voted_for {
                self.errors.push(format!(
                    "{at}changed its term-{} vote from {earlier} to {voted_for}",
                    state.term
                ));
            }
        }
        if state.role == Role::Leader {
            let supporters: Vec<NodeId> = votes_in_term
                .iter()
                .filter(|(_, &vote)| vote == node)
                .map(|(&voter, _)| voter)
                .collect();
            let existing = self.leaders.get(&state.term).copied();
            if existing.is_none() {
                self.leaders.insert(state.term, node);
            }
            if let Some(first) = existing.filter(|&first| first != node) {
                self.errors.push(format!(
                    "{at}second leader in term {} (first: {first})",
                    state.term
                ));
            }
            let own = self.membership_of(node)?;
            if existing.is_none() && !own.is_majority(&supporters) {
                let counted = supporters
                    .iter()
                    .filter(|&&voter| own.contains(voter))
                    .count();
                let joint = if own.is_joint() {
                    format!(", not a majority of both halves of {own}")
                } else {
                    String::new()
                };
                let error = format!(
                    "{at}leader in term {} with only {counted} observed votes of {}{joint}",
                    state.term,
                    own.size()
                );
                self.errors.push(error);
            }
        }
        Ok(())
    }

    fn on_applied(&mut self, time: SimTime, node: NodeId, index: i64, entry: LogEntry) {
        let at = at(time, node);
        let expected = self.next_apply.get(&node).copied().unwrap_or(1);
        if index != expected {
            self.errors.push(format!(
                "{at}applied index {index} but its next index was {expected}"
            ));
        }
        self.next_apply.insert(node, index + 1);
        match self.applied.get(&index) {
            None => {
                self.applied.insert(index, entry);
            }
            Some(first) if *first != entry => self.errors.push(format!(
                "{at}applied {entry} at index {index} where {first} was applied before"
            )),
            Some(_) => {}
        }
    }

    fn on_recovered(&mut self, node: NodeId) {
        self.next_apply.remove(&node);
    }
}

fn at(time: SimTime, node: NodeId) -> String {
    format!("t={} {node}: ", time.ticks())
}

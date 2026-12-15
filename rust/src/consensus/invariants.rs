//! Raft invariants over a trace (ADR-0008, ADR-0009), as Java's `RaftInvariants` checks them: evidence about one
//! observed run, not a proof for all runs. The port checks what the notes it has can show: election safety, term
//! monotonicity, vote discipline, leader legitimacy, pre-vote keeps the term, one leadership per term,
//! transfer discipline (ADR-0019), state-machine safety, apply order, each request run at most once per incarnation (ADR-0016),
//! snapshots taken at the last applied index with its term, and installed or restored with it (ADR-0020), and every read's
//! value and, for a linearizable read, its freshness (ADR-0018) over the trace; log matching and leader completeness
//! over the final logs; configuration discipline (ADR-0021); and equal state machines at equal applied indexes. The
//! checks of notes the port does not make yet (registered sessions, what a client had seen, disks) come with the
//! milestones that add those notes.

use super::reads::{ReadOutcome, Reads};
use super::values::{LogEntry, Membership, Raft, RaftNote, RaftState, RequestId, Role, Text};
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
        membership_indexes: bootstraps.keys().map(|&node| (node, 0)).collect(),
        ..TraceChecker::default()
    };
    let mut reads = Reads::default();
    for event in trace {
        if let Some(outcome) = reads.accept(event) {
            checker.on_read(&outcome);
        }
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
                    request,
                    duplicate,
                    membership,
                },
            ) => checker.on_applied(
                *time,
                *node,
                *index,
                LogEntry::of(*term, command.as_str(), *request, membership.clone())?,
                *duplicate,
            ),
            TraceEvent::Observed(
                time,
                node,
                RaftNote::Appended {
                    index,
                    term,
                    membership,
                    ..
                },
            ) => checker.on_appended(*time, *node, *index, *term, membership.as_ref())?,
            TraceEvent::Observed(_, node, RaftNote::MembershipAdopted { index, membership }) => {
                checker.memberships.insert(*node, membership.clone());
                checker.membership_indexes.insert(*node, *index);
            }
            TraceEvent::Observed(time, node, RaftNote::TransferStarted { term, target }) => {
                checker.on_transfer_started(*time, *node, *term, *target)?
            }
            TraceEvent::Observed(_, node, RaftNote::TransferAborted { .. }) => {
                checker.transferring.remove(node);
            }
            TraceEvent::Observed(time, node, RaftNote::SnapshotTaken { index, term }) => {
                checker.on_snapshot_taken(*time, *node, *index, *term)
            }
            TraceEvent::Observed(time, node, RaftNote::SnapshotInstalled { index, term }) => {
                checker.on_snapshot_loaded(*time, *node, "installed", *index, *term)
            }
            TraceEvent::Observed(time, node, RaftNote::SnapshotRestored { index, term }) => {
                checker.on_snapshot_loaded(*time, *node, "restored", *index, *term)
            }
            TraceEvent::Recovered(_, node) => checker.on_recovered(*node),
            _ => {}
        }
    }
    Ok(checker.errors)
}

/// Log matching and leader completeness over the final durable logs, for a cluster that started with the members
/// of `bootstrap`; `offsets` gives each node's snapshot index (0 without a snapshot, ADR-0020).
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

/// ADR-0034: a server's state machine as the final-state check compares it: the key-value state, the numbers each
/// client's implicit session executed (ADR-0016), each session's floor (ADR-0022), and how many commands it executed.
/// Registered sessions (ADR-0023) print empty until their milestone, as Java prints them for a server that saw none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedState {
    pub values: BTreeMap<String, String>,
    pub sessions: BTreeMap<NodeId, BTreeSet<i64>>,
    pub floors: BTreeMap<NodeId, i64>,
    pub executed: i64,
}

impl fmt::Display for AppliedState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let values: Vec<String> = self
            .values
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let sessions: Vec<String> = self
            .sessions
            .iter()
            .map(|(client, numbers)| {
                let numbers: Vec<String> = numbers.iter().map(i64::to_string).collect();
                format!("{client}=[{}]", numbers.join(", "))
            })
            .collect();
        let floors: Vec<String> = self
            .floors
            .iter()
            .map(|(client, floor)| format!("{client}={floor}"))
            .collect();
        write!(
            f,
            "AppliedState[values={{{}}}, sessions={{{}}}, floors={{{}}}, registered={{}}, executed={}]",
            values.join(", "),
            sessions.join(", "),
            floors.join(", "),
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
pub fn committed_membership(trace: &[TraceEvent<Raft>], bootstrap: &Membership) -> Membership {
    let mut committed = bootstrap.clone();
    let mut highest = 0;
    for event in trace {
        if let TraceEvent::Observed(
            _,
            _,
            RaftNote::Applied {
                index,
                membership: Some(membership),
                ..
            },
        ) = event
        {
            if *index > highest {
                committed = membership.clone();
                highest = *index;
            }
        }
    }
    committed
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
                request,
                membership,
                ..
            },
        ) = event
        {
            if !applied.contains_key(index) {
                applied.insert(
                    *index,
                    LogEntry::of(*term, command.as_str(), *request, membership.clone())?,
                );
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
    /// Each server's latest membership and the index it comes from (ADR-0021).
    memberships: BTreeMap<NodeId, Membership>,
    membership_indexes: BTreeMap<NodeId, i64>,
    /// The term of the last entry each node incarnation applied, or of its snapshot.
    last_applied_term: BTreeMap<NodeId, i64>,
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
    /// Each node incarnation's executed client requests (ADR-0016).
    executed: BTreeMap<NodeId, BTreeSet<RequestId>>,
    /// ADR-0019: each leader's transfer in progress, as (term, target).
    transferring: BTreeMap<NodeId, (i64, NodeId)>,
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
        if let Some(&(term, _)) = self.transferring.get(&node) {
            if state.role != Role::Leader || state.term != term {
                self.transferring.remove(&node);
            }
        }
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

    fn on_applied(
        &mut self,
        time: SimTime,
        node: NodeId,
        index: i64,
        entry: LogEntry,
        duplicate: bool,
    ) {
        let at = at(time, node);
        let expected = self.next_apply.get(&node).copied().unwrap_or(1);
        if index != expected {
            self.errors.push(format!(
                "{at}applied index {index} but its next index was {expected}"
            ));
        }
        self.next_apply.insert(node, index + 1);
        self.last_applied_term.insert(node, entry.term());
        // ADR-0016: each incarnation runs a request at most once, and ignores one only after running it. A request is
        // its client and number; copies may carry different floors (ADR-0022).
        if let Some(request) = entry.request().map(|request| request.identity()) {
            let requests = self.executed.entry(node).or_default();
            if !duplicate && !requests.insert(request) {
                self.errors.push(format!(
                    "{at}executed request {request} again at index {index}"
                ));
            }
            if duplicate && requests.insert(request) {
                self.errors.push(format!(
                    "{at}ignored request {request} at index {index} without having executed it"
                ));
            }
        }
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

    /// Transfer discipline (ADR-0019): a node starts a transfer only while leading its term, to another member,
    /// and appends nothing while it transfers.
    fn on_transfer_started(
        &mut self,
        time: SimTime,
        node: NodeId,
        term: i64,
        target: NodeId,
    ) -> Result<()> {
        if self.last_role.get(&node) != Some(&Role::Leader)
            || self.last_term.get(&node) != Some(&term)
        {
            self.errors.push(format!(
                "{}started a transfer to {target} in term {term} without leading it",
                at(time, node)
            ));
        }
        let own = self.membership_of(node)?.clone();
        if target == node {
            self.errors
                .push(format!("{}started a transfer to itself", at(time, node)));
        } else if !own.contains(target) {
            self.errors.push(format!(
                "{}started a transfer to {target}, outside its membership {own}",
                at(time, node)
            ));
        }
        self.transferring.insert(node, (term, target));
        Ok(())
    }

    fn on_appended(
        &mut self,
        time: SimTime,
        node: NodeId,
        index: i64,
        term: i64,
        membership: Option<&Membership>,
    ) -> Result<()> {
        if let Some((_, target)) = self.transferring.get(&node) {
            self.errors.push(format!(
                "{}appended entry {index} while transferring to {target}",
                at(time, node)
            ));
        }
        if let Some(membership) = membership {
            self.check_configuration(&at(time, node), node, index, term, membership)?;
        }
        Ok(())
    }

    /// ADR-0021: one server apart from the node's membership, or into or out of a joint configuration (ADR-0032),
    /// after applying the entry that membership comes from and an entry of this term (Ongaro, raft-dev, 10 July 2015).
    fn check_configuration(
        &mut self,
        at: &str,
        node: NodeId,
        index: i64,
        term: i64,
        next: &Membership,
    ) -> Result<()> {
        let previous = self.membership_of(node)?.clone();
        if !previous.may_change_to(next) {
            self.errors.push(format!(
                "{at}appended configuration {next} at index {index}, which may not follow {previous}"
            ));
        }
        let applied = self.next_apply.get(&node).copied().unwrap_or(1) - 1;
        let from = self.membership_indexes.get(&node).copied().unwrap_or(0);
        if applied < from {
            self.errors.push(format!(
                "{at}appended configuration entry {index} having applied through {applied}, before its \
                 configuration entry {from}"
            ));
        }
        if self.last_applied_term.get(&node) != Some(&term) {
            self.errors.push(format!(
                "{at}appended configuration entry {index} in term {term} before applying an entry of that term"
            ));
        }
        Ok(())
    }

    fn on_recovered(&mut self, node: NodeId) {
        self.next_apply.remove(&node);
        self.executed.remove(&node);
        self.last_applied_term.remove(&node);
    }

    /// Taken only at the node's last applied index, with the term applied there (ADR-0020).
    fn on_snapshot_taken(&mut self, time: SimTime, node: NodeId, index: i64, term: i64) {
        let last_applied = self.next_apply.get(&node).copied().unwrap_or(1) - 1;
        if index != last_applied {
            self.errors.push(format!(
                "{}took a snapshot at index {index} after applying through {last_applied}",
                at(time, node)
            ));
        }
        self.check_snapshot_term(time, node, "took", index, term);
    }

    /// Installed or restored: the node continues after the snapshot, having executed what it covers (ADR-0020).
    fn on_snapshot_loaded(
        &mut self,
        time: SimTime,
        node: NodeId,
        verb: &str,
        index: i64,
        term: i64,
    ) {
        self.check_snapshot_term(time, node, verb, index, term);
        self.next_apply.insert(node, index + 1);
        self.last_applied_term.insert(node, term);
        let requests: BTreeSet<RequestId> = self
            .applied
            .range(..=index)
            .filter_map(|(_, entry)| entry.request().map(|request| request.identity()))
            .collect();
        self.executed.insert(node, requests);
    }

    fn check_snapshot_term(
        &mut self,
        time: SimTime,
        node: NodeId,
        verb: &str,
        index: i64,
        term: i64,
    ) {
        let applied = self.applied.get(&index);
        if applied.is_none_or(|entry| entry.term() != term) {
            self.errors.push(format!(
                "{}{verb} a snapshot at index {index} of term {term} where {} was applied",
                at(time, node),
                match applied {
                    None => "nothing".to_string(),
                    Some(entry) => format!("an entry of term {}", entry.term()),
                }
            ));
        }
    }
}

impl TraceChecker {
    fn on_read(&mut self, outcome: &ReadOutcome) {
        let at = at(outcome.answered_at, outcome.client);
        let read = &outcome.read;
        if !outcome.value_matches() {
            self.errors.push(format!(
                "{at}read {}={} at index {} where the log gives {}",
                read.key,
                Text(read.value.as_deref()),
                read.index,
                Text(outcome.expected.as_deref())
            ));
        }
        if read.mode.linearizable() && outcome.stale() {
            self.errors.push(format!(
                "{at}linearizable read of {} at index {} missed a write acknowledged at index {} before it began",
                read.key, read.index, outcome.acknowledged_index
            ));
        }
    }
}

fn at(time: SimTime, node: NodeId) -> String {
    format!("t={} {node}: ", time.ticks())
}

//! Raft invariants over a trace (ADR-0008, ADR-0009), as Java's `RaftInvariants` checks them: evidence about one
//! observed run, not a proof for all runs. The port checks what the notes it has can show: election safety, term
//! monotonicity, vote discipline, leader legitimacy, pre-vote keeps the term, one leadership per term,
//! transfer discipline (ADR-0019), state-machine safety, apply order, each request run at most once per incarnation (ADR-0016),
//! snapshots taken at the last applied index with its term, and installed or restored with it (ADR-0020), and every read's
//! value and, for a linearizable read, its freshness (ADR-0018) over the trace, and for a read whose query carried
//! what its client had seen, that it reflects the client's acknowledged own writes and earlier answers (ADR-0036);
//! log matching and leader completeness over the final logs; configuration discipline (ADR-0021); session records
//! (ADR-0023); and equal state machines at equal applied indexes. A server that recovered from what its disk held is
//! checked from that state on, and a server that halted met a state Raft rules out: a violation (ADR-0038).

use super::reads::{ReadOutcome, Reads};
use super::snapshot::RegisteredSession;
use super::values::{
    LogEntry, Membership, Raft, RaftNote, RaftState, RequestId, Role, Text, REGISTER,
};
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
                    expired,
                    time: entry_time,
                },
            ) => checker.on_applied(
                *time,
                *node,
                *index,
                LogEntry::of(*term, command.as_str(), *request, membership.clone())?
                    .at(*entry_time)?,
                *duplicate,
                *expired,
            ),
            TraceEvent::Observed(
                time,
                node,
                RaftNote::SessionExpired {
                    index,
                    session,
                    evicted,
                    ..
                },
            ) => checker.on_session_expired(*time, *node, *index, *session, *evicted),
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
            TraceEvent::Observed(_, node, RaftNote::DiskRestored { term, vote, .. }) => {
                checker.on_disk_restored(*node, *term, *vote)
            }
            TraceEvent::Observed(time, node, RaftNote::Halted(reason)) => checker
                .errors
                .push(format!("{}halted: {reason}", at(*time, *node))),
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
/// client's implicit session executed (ADR-0016), each session's floor (ADR-0022), the registered sessions open
/// (ADR-0023), and how many commands it executed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedState {
    pub values: BTreeMap<String, String>,
    pub sessions: BTreeMap<NodeId, BTreeSet<i64>>,
    pub floors: BTreeMap<NodeId, i64>,
    pub registered: BTreeMap<i64, RegisteredSession>,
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
        let registered: Vec<String> = self
            .registered
            .iter()
            .map(|(id, session)| format!("{id}={session}"))
            .collect();
        write!(
            f,
            "AppliedState[values={{{}}}, sessions={{{}}}, floors={{{}}}, registered={{{}}}, executed={}]",
            values.join(", "),
            sessions.join(", "),
            floors.join(", "),
            registered.join(", "),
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
                time,
                ..
            },
        ) = event
        {
            if !applied.contains_key(index) {
                applied.insert(
                    *index,
                    LogEntry::of(*term, command.as_str(), *request, membership.clone())?
                        .at(*time)?,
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
    /// Each node incarnation's open registered sessions (ADR-0023): the registration that opened each, as its
    /// identity, and the index of the latest entry applied in it (ADR-0030).
    open_sessions: BTreeMap<NodeId, BTreeMap<i64, Open>>,
    /// ADR-0030: whether the registration at each index opened a session, as the first node to apply it decided.
    registration_opened: BTreeMap<i64, bool>,
    /// The sessions each node expired since it last applied an entry, before the next one, each marked when evicted.
    expiring: BTreeMap<NodeId, BTreeMap<i64, bool>>,
    /// The sessions expired just before each index, as the first node to apply it expired them.
    expired_at: BTreeMap<i64, BTreeMap<i64, bool>>,
    /// ADR-0030: the sessions each node evicted since it last applied an entry, before the next one.
    evicting: BTreeMap<NodeId, BTreeSet<i64>>,
}

/// ADR-0030: an open registered session, by the registration that opened it, and its latest entry's index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Open {
    registration: RequestId,
    last_index: i64,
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
        expired: bool,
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
        self.check_expiries(&at, node, index);
        self.check_evictions(&at, node, index, &entry, duplicate, expired);
        // ADR-0016: each incarnation runs a request at most once, and ignores one only after running it. A request is
        // its client, session, and number; copies may carry different floors (ADR-0022) and name different predecessors
        // (ADR-0028). A registration may open a
        // session again once its first is gone (ADR-0030; check_registration).
        if let Some(request) = entry.request().map(|request| request.identity()) {
            let executed = !duplicate && !expired;
            let registration = entry.command() == REGISTER;
            let requests = self.executed.entry(node).or_default();
            if executed && !requests.insert(request) && !registration {
                self.errors.push(format!(
                    "{at}executed request {request} again at index {index}"
                ));
            }
            if duplicate && requests.insert(request) && !registration {
                self.errors.push(format!(
                    "{at}ignored request {request} at index {index} without having executed it"
                ));
            }
            let full = entry.request().expect("a request was matched above");
            // ADR-0028: a request that names the write before it runs only after this incarnation ran that write.
            if executed {
                if let Some(previous) = full
                    .predecessor()
                    .filter(|previous| !requests.contains(previous))
                {
                    self.errors.push(format!(
                        "{at}executed request {request} at index {index} before the request it follows, {previous}"
                    ));
                }
            }
            self.check_session(&at, node, index, &entry, full, duplicate, expired);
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

    /// ADR-0023: the sessions this node expired just before `index` are those the first node to apply it expired
    /// there.
    fn check_expiries(&mut self, at: &str, node: NodeId, index: i64) {
        let expired = std::mem::take(self.expiring.entry(node).or_default());
        match self.expired_at.get(&index) {
            None => {
                self.expired_at.insert(index, expired);
            }
            Some(first) if *first != expired => self.errors.push(format!(
                "{at}expired sessions {} before index {index} where {} were expired before",
                removals(&expired),
                removals(first)
            )),
            Some(_) => {}
        }
    }

    /// ADR-0030: the sessions a node evicted just before an index are evicted for a registration that opens one.
    fn check_evictions(
        &mut self,
        at: &str,
        node: NodeId,
        index: i64,
        entry: &LogEntry,
        duplicate: bool,
        expired: bool,
    ) {
        let executed = !duplicate && !expired;
        if let Some(evicted) = self.evicting.remove(&node) {
            if !evicted.is_empty() && (entry.command() != REGISTER || !executed) {
                let names: Vec<String> = evicted.iter().map(i64::to_string).collect();
                self.errors.push(format!(
                    "{at}evicted sessions [{}] before index {index}, which opens no session",
                    names.join(", ")
                ));
            }
        }
    }

    /// ADR-0023: a registration opens its session for its client; a request in a registered session runs or is
    /// ignored only while the session is open for the request's client, and is answered as expired only when it is
    /// not.
    #[allow(clippy::too_many_arguments)]
    fn check_session(
        &mut self,
        at: &str,
        node: NodeId,
        index: i64,
        entry: &LogEntry,
        request: RequestId,
        duplicate: bool,
        expired: bool,
    ) {
        if entry.command() == REGISTER {
            self.check_registration(at, node, index, request.identity(), duplicate, expired);
            return;
        }
        let session = request.session();
        if session == 0 {
            if expired {
                self.errors.push(format!(
                    "{at}answered request {request} at index {index} as expired in its implicit session"
                ));
            }
            return;
        }
        let sessions = self.open_sessions.entry(node).or_default();
        let record = sessions.get(&session).copied();
        let open = record.is_some_and(|record| record.registration.client() == request.client());
        if !expired && !open {
            self.errors.push(format!(
                "{at}{} request {request} at index {index} in session {session}, which was not open",
                if duplicate { "ignored" } else { "executed" }
            ));
        }
        if expired && open {
            self.errors.push(format!(
                "{at}answered request {request} at index {index} as expired in open session {session}"
            ));
        }
        if let (true, false, Some(record)) = (open, expired, record) {
            sessions.insert(
                session,
                Open {
                    registration: record.registration,
                    last_index: index,
                },
            );
        }
    }

    /// ADR-0030: a registration opens a session only while none it opened is open here, and is a duplicate only
    /// while one is, which it then uses; every node decides alike at an index.
    fn check_registration(
        &mut self,
        at: &str,
        node: NodeId,
        index: i64,
        registration: RequestId,
        duplicate: bool,
        expired: bool,
    ) {
        let executed = !duplicate && !expired;
        let sessions = self.open_sessions.entry(node).or_default();
        let earlier = sessions
            .iter()
            .filter(|(_, open)| open.registration == registration)
            .map(|(id, _)| *id)
            .next_back();
        if expired {
            self.errors.push(format!(
                "{at}answered registration {registration} at index {index} as expired"
            ));
        } else if executed && earlier.is_some() {
            self.errors.push(format!(
                "{at}opened session {index} for registration {registration} while session {}, which it opened, \
                 was open",
                earlier.expect("checked above")
            ));
        } else if duplicate && earlier.is_none() {
            self.errors.push(format!(
                "{at}ignored registration {registration} at index {index} with no session it opened open"
            ));
        }
        let opened = Open {
            registration,
            last_index: index,
        };
        if executed {
            sessions.insert(index, opened);
        } else if let Some(earlier) = earlier {
            sessions.insert(earlier, opened);
        }
        match self.registration_opened.get(&index) {
            None => {
                self.registration_opened.insert(index, executed);
            }
            Some(&first) if first != executed => self.errors.push(format!(
                "{at}{} registration {registration} at index {index} where the first node to apply it {}",
                if executed { "opened a session for" } else { "ignored" },
                if first { "opened one" } else { "ignored it" }
            )),
            Some(_) => {}
        }
    }

    /// ADR-0023: only an open session expires, just before the node's next index.
    fn on_session_expired(
        &mut self,
        time: SimTime,
        node: NodeId,
        index: i64,
        session: i64,
        evicted: bool,
    ) {
        let at = at(time, node);
        let next = self.next_apply.get(&node).copied().unwrap_or(1);
        if index != next {
            self.errors.push(format!(
                "{at}expired session {session} before index {index} but its next index was {next}"
            ));
        }
        let sessions = self.open_sessions.entry(node).or_default();
        if evicted && sessions.contains_key(&session) {
            // ADR-0030: only the least recently used open session is evicted; the first of equals, as Java's min.
            let mut least_recent: Option<(i64, i64)> = None;
            for (id, open) in sessions.iter() {
                if least_recent.is_none_or(|(_, last)| open.last_index < last) {
                    least_recent = Some((*id, open.last_index));
                }
            }
            let (least_recent, _) = least_recent.expect("the session is open");
            if least_recent != session {
                self.errors.push(format!(
                    "{at}evicted session {session} before index {index} while session {least_recent} was less \
                     recently used"
                ));
            }
            self.evicting.entry(node).or_default().insert(session);
        }
        if self
            .open_sessions
            .entry(node)
            .or_default()
            .remove(&session)
            .is_none()
        {
            self.errors
                .push(format!("{at}expired session {session}, which was not open"));
        }
        self.expiring
            .entry(node)
            .or_default()
            .insert(session, evicted);
    }

    /// ADR-0038: the server restarts from what its disk kept, so its term and vote are checked from there: votes it
    /// cast in later terms, or a vote its disk lost in that term, no longer count as its.
    fn on_disk_restored(&mut self, node: NodeId, term: i64, vote: Option<NodeId>) {
        let before = self.last_term.insert(node, term);
        if self.last_role.insert(node, Role::Follower) == Some(Role::Leader) {
            // Its leadership of the term it held before the crash ended there, whatever its disk kept.
            self.leaderships_ended
                .entry(node)
                .or_default()
                .insert(before.expect("a leader had a term"));
        }
        for (_, cast) in self.votes.range_mut(term + 1..) {
            cast.remove(&node);
        }
        let votes_in_term = self.votes.entry(term).or_default();
        match vote {
            None => {
                votes_in_term.remove(&node);
            }
            Some(vote) => {
                votes_in_term.insert(node, vote);
            }
        }
    }

    fn on_recovered(&mut self, node: NodeId) {
        self.next_apply.remove(&node);
        self.executed.remove(&node);
        self.last_applied_term.remove(&node);
        self.open_sessions.remove(&node);
        self.expiring.remove(&node);
        self.evicting.remove(&node);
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
        let open = self.sessions_through(index);
        self.open_sessions.insert(node, open);
        self.expiring.remove(&node);
        self.evicting.remove(&node);
    }

    /// The registered sessions open after applying every index up to `index`, with their latest entries, replayed
    /// from the entries the first node applied there: the sessions expired before each index go, a registration opens
    /// one or uses the one it opened (ADR-0030), and a request in an open session uses it.
    fn sessions_through(&self, index: i64) -> BTreeMap<i64, Open> {
        let mut open: BTreeMap<i64, Open> = BTreeMap::new();
        for (&at, entry) in self.applied.range(..=index) {
            if let Some(expired) = self.expired_at.get(&at) {
                open.retain(|session, _| !expired.contains_key(session));
            }
            let Some(request) = entry.request() else {
                continue;
            };
            if entry.command() == REGISTER {
                if self.registration_opened.get(&at).copied().unwrap_or(true) {
                    open.insert(
                        at,
                        Open {
                            registration: request.identity(),
                            last_index: at,
                        },
                    );
                } else {
                    for kept in open.values_mut() {
                        if kept.registration == request.identity() {
                            kept.last_index = at;
                        }
                    }
                }
            } else if request.session() != 0 {
                if let Some(kept) = open.get_mut(&request.session()) {
                    if kept.registration.client() == request.client() {
                        kept.last_index = at;
                    }
                }
            }
        }
        open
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
        if outcome.before.tracked && outcome.missed_own_write() {
            self.errors.push(format!(
                "{at}read of {} at index {} missed its own write at index {}, acknowledged before it sent the query",
                read.key, read.index, outcome.before.own_write
            ));
        }
        if outcome.before.tracked && outcome.went_backward() {
            self.errors.push(format!(
                "{at}read of {} at index {} went back from index {}, read before it sent the query",
                read.key, read.index, outcome.before.answered
            ));
        }
    }
}

/// The sessions in order, an evicted one marked as such, as Java prints a list: `[2, 3 (evicted)]`.
fn removals(removed: &BTreeMap<i64, bool>) -> String {
    let names: Vec<String> = removed
        .iter()
        .map(|(session, evicted)| {
            if *evicted {
                format!("{session} (evicted)")
            } else {
                session.to_string()
            }
        })
        .collect();
    format!("[{}]", names.join(", "))
}

fn at(time: SimTime, node: NodeId) -> String {
    format!("t={} {node}: ", time.ticks())
}

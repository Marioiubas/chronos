//! Every [`Metric`] of one finished run (ADR-0011), ported from Java's `RunMetrics`: computed from the typed trace
//! and the final cluster, never from text. A value is missing (`None`) only where a metric says so. No-op,
//! configuration, registration, and keep-alive entries are not client commands, so the accepted and applied counts,
//! and the client metrics, leave them out.

use super::metric::Metric;
use crate::consensus::{
    invariants, transfers, Membership, Raft, RaftBody, RaftCluster, RaftNote, ReadMode, Reads,
    RequestId, Role, TransferResult, KEEPALIVE, NOOP, REGISTER, SYNC_TIMER,
};
use crate::core::NodeId;
use crate::error::{state, Result};
use crate::network::{MessageBody, Topology, TraceEvent};
use std::collections::{BTreeMap, BTreeSet};

/// A finished run: the cluster at its last tick and the scheduler events it processed (Java's `ScenarioRun`).
pub struct ScenarioRun {
    pub cluster: RaftCluster,
    pub events: u64,
}

/// The value of every metric of one run.
pub struct RunMetrics {
    values: BTreeMap<Metric, Option<i64>>,
}

/// An applied client entry, as the first applied note of its index gives it.
struct ClientEntry {
    request: RequestId,
    command: String,
    executed: bool,
}

/// An entry as State Machine Safety compares it: term, command, request, membership, and time (Java's `LogEntry`).
type Entry = (i64, String, Option<RequestId>, Option<Membership>, i64);

impl RunMetrics {
    /// This metric's value; `None` where the metric is missing.
    pub fn get(&self, metric: Metric) -> Option<i64> {
        self.values.get(&metric).copied().flatten()
    }

    /// Measures a finished run.
    pub fn of(run: &ScenarioRun) -> Result<RunMetrics> {
        let cluster = &run.cluster;
        let trace = cluster.network().trace();
        let mut sent = 0;
        let mut delivered = 0;
        let mut dropped = 0;
        let mut commands = 0;
        let mut rejected = 0;
        let mut final_term = 0;
        let mut first_leader: Option<(u64, NodeId)> = None;
        // Entries as (index, term, command) so equal commands at different positions stay distinct.
        let mut accepted: BTreeSet<(i64, i64, String)> = BTreeSet::new();
        let mut applied: BTreeSet<(i64, i64, String)> = BTreeSet::new();
        let mut requests = 0;
        let mut completed = 0;
        let mut snapshots_taken = 0;
        let mut snapshots_sent = 0;
        let mut snapshots_installed = 0;
        let mut entries_sent = 0;
        let mut changes = 0;
        let mut changes_committed = 0;
        let mut changes_aborted = 0;
        let mut change_ticks = 0;
        // When the change of each term started; a term has one leader, which makes one change at a time.
        let mut change_starts: BTreeMap<i64, u64> = BTreeMap::new();
        // Each log index applied for a client request, once.
        let mut client_entries: BTreeMap<i64, ClientEntry> = BTreeMap::new();
        // Messages each node sent and received (ADR-0022).
        let mut traffic: BTreeMap<NodeId, i64> = BTreeMap::new();
        let mut answered = 0;
        let mut last_completion = 0;
        // ADR-0023: registration indexes applied anywhere, sessions expired anywhere, and expiry answers.
        let mut registrations = BTreeSet::new();
        let mut expired_sessions = BTreeSet::new();
        let mut expired_replies = 0;
        // Probe rounds as leader, term, and round (ADR-0027).
        let mut rounds = BTreeSet::new();
        let mut held = 0;
        let mut held_reads = 0;
        // ADR-0030: registrations applied as copies, sessions evicted, sessions lost, and keep-alives sent again.
        let mut copies = BTreeSet::new();
        let mut evicted = BTreeSet::new();
        let mut lost = 0;
        let mut keep_alives = BTreeSet::new();
        let mut keep_alive_retries = 0;
        let mut records = 0;
        let mut snapshot_records = 0;
        for event in trace {
            match event {
                TraceEvent::Sent(_, message) => {
                    sent += 1;
                    let payload = message.body().payload();
                    records += payload;
                    *traffic.entry(message.source()).or_insert(0) += 1;
                    match message.body() {
                        RaftBody::ClientRequest {
                            command, sequence, ..
                        } => {
                            if is_client_command(command) {
                                requests += 1;
                            } else if command == KEEPALIVE
                                && !keep_alives.insert((message.source(), *sequence))
                            {
                                keep_alive_retries += 1;
                            }
                        }
                        RaftBody::ClientReply { expired: true, .. } => expired_replies += 1,
                        RaftBody::InstallSnapshot { .. } => {
                            snapshot_records += payload;
                            snapshots_sent += 1;
                        }
                        RaftBody::AppendEntries {
                            term,
                            entries,
                            probe,
                            ..
                        } => {
                            entries_sent += entries.len() as i64;
                            if *probe > 0 {
                                rounds.insert((message.source(), *term, *probe));
                            }
                        }
                        _ => {}
                    }
                }
                TraceEvent::Delivered(_, message) => {
                    delivered += 1;
                    *traffic.entry(message.destination()).or_insert(0) += 1;
                }
                TraceEvent::Dropped(..) => dropped += 1,
                TraceEvent::Input(..) => commands += 1,
                TraceEvent::Observed(time, node, note) => match note {
                    RaftNote::State(observed) => {
                        final_term = final_term.max(observed.term);
                        if observed.role == Role::Leader && first_leader.is_none() {
                            first_leader = Some((time.ticks(), *node));
                        }
                    }
                    RaftNote::CommandRejected { .. } => rejected += 1,
                    RaftNote::CommandCompleted { .. } => {
                        completed += 1;
                        last_completion = last_completion.max(time.ticks());
                    }
                    RaftNote::QueryAnswered(_) => {
                        answered += 1;
                        last_completion = last_completion.max(time.ticks());
                    }
                    RaftNote::SnapshotTaken { .. } => snapshots_taken += 1,
                    RaftNote::SessionExpired {
                        session,
                        evicted: by_bound,
                        ..
                    } => {
                        expired_sessions.insert(*session);
                        if *by_bound {
                            evicted.insert(*session);
                        }
                    }
                    RaftNote::SessionLost { .. } => lost += 1,
                    RaftNote::SnapshotInstalled { .. } => snapshots_installed += 1,
                    RaftNote::RequestHeld(_) => held += 1,
                    RaftNote::QueryHeld { .. } => held_reads += 1,
                    RaftNote::MembershipChangeStarted { term, .. } => {
                        changes += 1;
                        change_starts.insert(*term, time.ticks());
                    }
                    RaftNote::MembershipChangeCommitted { term, .. } => {
                        changes_committed += 1;
                        let Some(start) = change_starts.remove(term) else {
                            return state(format!(
                                "A change of term {term} committed without a start"
                            ));
                        };
                        change_ticks += (time.ticks() - start) as i64;
                    }
                    RaftNote::MembershipChangeAborted { term, .. } => {
                        changes_aborted += 1;
                        change_starts.remove(term);
                    }
                    RaftNote::Appended {
                        index,
                        term,
                        command,
                        membership,
                    } => {
                        if is_command(command, membership.is_some()) {
                            accepted.insert((*index, *term, command.clone()));
                        }
                    }
                    RaftNote::Applied {
                        index,
                        term,
                        command,
                        request,
                        duplicate,
                        membership,
                        expired,
                        ..
                    } => {
                        if is_command(command, membership.is_some()) {
                            applied.insert((*index, *term, command.clone()));
                        }
                        if let Some(request) = request {
                            if is_client_command(command) {
                                client_entries.entry(*index).or_insert_with(|| ClientEntry {
                                    request: *request,
                                    command: command.clone(),
                                    executed: !*duplicate && !*expired,
                                });
                            }
                        }
                        if command == REGISTER {
                            if *duplicate {
                                copies.insert(*index);
                            } else {
                                registrations.insert(*index);
                            }
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        let never_applied = accepted
            .iter()
            .filter(|entry| !applied.contains(entry))
            .count();
        // Executions per client command, identified by client and command text (a client's commands are distinct).
        let mut executions: BTreeMap<(NodeId, &str), i64> = BTreeMap::new();
        for entry in client_entries.values().filter(|entry| entry.executed) {
            *executions
                .entry((entry.request.client(), entry.command.as_str()))
                .or_insert(0) += 1;
        }
        let clients = cluster.clients();
        let client_commands: usize = clients.values().map(|client| client.commands().len()).sum();
        let operations: usize = clients
            .values()
            .map(|client| client.operations().len())
            .sum();
        let members = cluster.members();
        let reads = Reads::of(trace);
        let transfers = transfers(trace)?;
        let count = |n: usize| Some(n as i64);
        let mut values: BTreeMap<Metric, Option<i64>> = BTreeMap::new();
        let mut put = |metric: Metric, value: Option<i64>| {
            values.insert(metric, value);
        };
        put(Metric::Events, Some(run.events as i64));
        put(Metric::Sent, Some(sent));
        put(Metric::Delivered, Some(delivered));
        put(Metric::Dropped, Some(dropped));
        put(
            Metric::FirstLeaderTick,
            first_leader.map(|(tick, _)| tick as i64),
        );
        put(Metric::LeaderTerms, count(invariants::leaders(trace).len()));
        put(Metric::FinalTerm, Some(final_term));
        put(Metric::Commands, Some(commands));
        put(Metric::Rejected, Some(rejected));
        put(Metric::Accepted, count(accepted.len()));
        put(Metric::Applied, count(applied.len()));
        put(Metric::AcceptedNotApplied, count(never_applied));
        put(Metric::Converged, Some(cluster.converged()? as i64));
        put(Metric::Violations, count(cluster.violations()?.len()));
        put(Metric::ClientCommands, count(client_commands));
        put(Metric::ClientRequests, Some(requests));
        put(Metric::ClientCompleted, Some(completed));
        put(Metric::ClientExecuted, count(executions.len()));
        put(
            Metric::ClientDuplicates,
            Some(executions.values().map(|n| n - 1).sum()),
        );
        put(Metric::ClientReads, count(reads.len()));
        put(
            Metric::StaleReads,
            count(reads.iter().filter(|read| read.stale()).count()),
        );
        put(
            Metric::ReadTicks,
            Some(reads.iter().map(|read| read.ticks()).sum()),
        );
        put(
            Metric::LeaseReads,
            count(reads.iter().filter(|read| read.read.lease).count()),
        );
        put(
            Metric::LeaseFallbacks,
            count(
                reads
                    .iter()
                    .filter(|read| read.read.mode == ReadMode::Lease && !read.read.lease)
                    .count(),
            ),
        );
        put(Metric::ProbeRounds, count(rounds.len()));
        let mut handed_over_ticks = 0;
        let mut handed_over = 0;
        for transfer in &transfers {
            if transfer.result == TransferResult::Completed {
                handed_over += 1;
                handed_over_ticks += transfer.ticks()? as i64;
            }
        }
        put(Metric::Transfers, count(transfers.len()));
        put(Metric::TransfersCompleted, Some(handed_over));
        put(
            Metric::TransfersAborted,
            count(
                transfers
                    .iter()
                    .filter(|transfer| transfer.result == TransferResult::Aborted)
                    .count(),
            ),
        );
        put(Metric::TransferTicks, Some(handed_over_ticks));
        put(Metric::SnapshotsTaken, Some(snapshots_taken));
        put(Metric::SnapshotsSent, Some(snapshots_sent));
        put(Metric::SnapshotsInstalled, Some(snapshots_installed));
        put(Metric::EntriesSent, Some(entries_sent));
        put(
            Metric::MaxLog,
            count(cluster.logs().values().map(Vec::len).max().unwrap_or(0)),
        );
        put(Metric::MembershipChanges, Some(changes));
        put(Metric::MembershipCommitted, Some(changes_committed));
        put(Metric::MembershipAborted, Some(changes_aborted));
        put(Metric::MembershipTicks, Some(change_ticks));
        put(
            Metric::ClientFinish,
            (operations > 0 && (completed + answered) as usize == operations)
                .then_some(last_completion as i64),
        );
        put(
            Metric::ReorderedWrites,
            Some(reordered(cluster, &client_entries)),
        );
        let mut largest = 0;
        let mut live = 0;
        let mut peak = 0;
        for id in &members {
            let node = cluster.node(*id)?;
            largest = largest.max(node.largest_session());
            live = live.max(node.live_sessions());
            // members() is every server, spares and servers a membership change removed included.
            peak = peak.max(node.peak_sessions());
        }
        put(Metric::SessionSize, count(largest));
        put(
            Metric::BusiestMessages,
            Some(
                members
                    .iter()
                    .map(|id| traffic.get(id).copied().unwrap_or(0))
                    .max()
                    .unwrap_or(0),
            ),
        );
        put(Metric::Registrations, count(registrations.len()));
        put(Metric::SessionsExpired, count(expired_sessions.len()));
        put(Metric::ExpiredReplies, Some(expired_replies));
        put(Metric::SessionsLive, count(live));
        put(Metric::HeldWrites, Some(held));
        put(Metric::DuplicateRegistrations, count(copies.len()));
        put(Metric::SessionsEvicted, count(evicted.len()));
        put(Metric::SessionsPeak, count(peak));
        put(Metric::SessionsLost, Some(lost));
        put(Metric::KeepaliveRetries, Some(keep_alive_retries));
        put(Metric::RecordsSent, Some(records));
        put(Metric::SnapshotRecords, Some(snapshot_records));
        put(Metric::CatchUpTicks, catch_up_ticks(trace, &members));
        put(
            Metric::FarMessages,
            Some(far_messages(trace, cluster.network().topology())?),
        );
        put(
            Metric::FirstLeader,
            first_leader.map(|(_, node)| node.number() as i64),
        );
        put(
            Metric::MissedOwnWrites,
            count(reads.iter().filter(|read| read.missed_own_write()).count()),
        );
        put(
            Metric::BackwardReads,
            count(reads.iter().filter(|read| read.went_backward()).count()),
        );
        put(Metric::HeldReads, Some(held_reads));
        drop(clients);
        disk(trace, &mut values);
        clocks(cluster, &mut values);
        if values.len() != Metric::ALL.len() {
            return state("Every metric needs a value (or an explicit empty one)");
        }
        Ok(RunMetrics { values })
    }
}

/// ADR-0038, from the trace: syncs, writes lost in crashes, votes granted to a second candidate in a term, terms whose
/// leadership started twice, indexes applied with two different entries, and halts. Each is 0 in a run without a disk.
fn disk(trace: &[TraceEvent<Raft>], values: &mut BTreeMap<Metric, Option<i64>>) {
    let mut syncs = 0;
    let mut writes_lost = 0;
    let mut halts = 0;
    let mut granted: BTreeMap<(NodeId, i64), BTreeSet<NodeId>> = BTreeMap::new();
    let mut leaderships: BTreeMap<i64, i64> = BTreeMap::new();
    let mut leading: BTreeMap<NodeId, i64> = BTreeMap::new();
    let mut applied: BTreeMap<i64, Entry> = BTreeMap::new();
    let mut replaced = BTreeSet::new();
    for event in trace {
        match event {
            TraceEvent::TimerFired(_, _, timer) if timer == SYNC_TIMER => syncs += 1,
            TraceEvent::Observed(_, _, RaftNote::DiskRestored { lost, .. }) => writes_lost += lost,
            TraceEvent::Observed(_, _, RaftNote::Halted(_)) => halts += 1,
            TraceEvent::Observed(_, node, RaftNote::State(observed)) => {
                // A leadership starts when a server is observed leading a term it was not leading at its last note.
                let led = if observed.role == Role::Leader {
                    leading.insert(*node, observed.term)
                } else {
                    leading.remove(node)
                };
                if observed.role == Role::Leader && led != Some(observed.term) {
                    *leaderships.entry(observed.term).or_insert(0) += 1;
                }
            }
            TraceEvent::Crashed(_, node) => {
                leading.remove(node);
            }
            TraceEvent::Observed(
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
            ) => {
                let entry: Entry = (*term, command.clone(), *request, membership.clone(), *time);
                match applied.get(index) {
                    None => {
                        applied.insert(*index, entry);
                    }
                    Some(first) if *first != entry => {
                        replaced.insert(*index);
                    }
                    Some(_) => {}
                }
            }
            TraceEvent::Sent(_, message) => {
                if let RaftBody::VoteReply {
                    term,
                    granted: true,
                } = message.body()
                {
                    granted
                        .entry((message.source(), *term))
                        .or_default()
                        .insert(message.destination());
                }
            }
            _ => {}
        }
    }
    let double_votes: i64 = granted
        .values()
        .map(|candidates| candidates.len() as i64 - 1)
        .sum();
    values.insert(Metric::Syncs, Some(syncs));
    values.insert(Metric::WritesLost, Some(writes_lost));
    values.insert(Metric::DoubleVotes, Some(double_votes));
    values.insert(
        Metric::SplitTerms,
        Some(leaderships.values().filter(|count| **count > 1).count() as i64),
    );
    values.insert(Metric::LostCommits, Some(replaced.len() as i64));
    values.insert(Metric::Halts, Some(halts));
}

/// ADR-0029, over the servers (the topology's nodes that are not clients): lease answers sent while a server had been
/// observed leading a later term than the answering leader's; the spread of the server clock rates in force at the end
/// of each tick; and the first leader's rank by clock rate.
fn clocks(cluster: &RaftCluster, values: &mut BTreeMap<Metric, Option<i64>>) {
    let clients: BTreeSet<NodeId> = cluster.clients().keys().copied().collect();
    let servers: BTreeSet<NodeId> = cluster
        .network()
        .topology()
        .nodes()
        .iter()
        .copied()
        .filter(|node| !clients.contains(node))
        .collect();
    let mut rates: BTreeMap<NodeId, i64> = servers.iter().map(|&server| (server, 1000)).collect();
    let mut terms: BTreeMap<NodeId, i64> = BTreeMap::new();
    let mut newest_leader_term = 0;
    let mut overlaps = 0;
    let mut spread = 1000;
    let mut changed_at: Option<u64> = None;
    let mut rank: Option<i64> = None;
    for event in cluster.network().trace() {
        if changed_at.is_some_and(|at| event.time().ticks() != at) {
            spread = spread.max(spread_of(&rates));
            changed_at = None;
        }
        match event {
            TraceEvent::ClockChanged(time, node, rate) if servers.contains(node) => {
                rates.insert(*node, *rate as i64);
                changed_at = Some(time.ticks());
            }
            TraceEvent::Observed(_, node, RaftNote::State(observed)) => {
                terms.insert(*node, observed.term);
                if observed.role == Role::Leader {
                    newest_leader_term = newest_leader_term.max(observed.term);
                    if rank.is_none() {
                        let own = rates.get(node).copied().unwrap_or(1000);
                        rank =
                            Some(1 + rates.values().filter(|other| **other > own).count() as i64);
                    }
                }
            }
            TraceEvent::Sent(_, message) => {
                if let RaftBody::QueryReply { lease: true, .. } = message.body() {
                    if newest_leader_term > terms.get(&message.source()).copied().unwrap_or(0) {
                        overlaps += 1;
                    }
                }
            }
            _ => {}
        }
    }
    if changed_at.is_some() {
        spread = spread.max(spread_of(&rates));
    }
    values.insert(Metric::LeaseOverlaps, Some(overlaps));
    values.insert(Metric::ClockSpread, Some(spread));
    values.insert(Metric::FirstLeaderRank, rank);
}

/// ADR-0034: for each recovery of a member, the ticks until it applied the highest index any server had applied when
/// it recovered (its own snapshot restored counts), summed; `None` when one never got there before its next crash or
/// the end.
pub fn catch_up_ticks(trace: &[TraceEvent<Raft>], members: &[NodeId]) -> Option<i64> {
    let mut applied: BTreeMap<NodeId, i64> = BTreeMap::new();
    let mut recovering: BTreeMap<NodeId, (i64, i64)> = BTreeMap::new();
    let mut total = 0;
    let mut missing = false;
    for event in trace {
        let (time, node, index) = match event {
            TraceEvent::Recovered(time, node) if members.contains(node) => {
                let highest = applied.values().copied().max().unwrap_or(0);
                recovering.insert(*node, (time.ticks() as i64, highest));
                continue;
            }
            TraceEvent::Crashed(_, node) => {
                missing |= recovering.remove(node).is_some();
                continue;
            }
            TraceEvent::Observed(time, node, RaftNote::Applied { index, .. })
            | TraceEvent::Observed(time, node, RaftNote::SnapshotInstalled { index, .. })
            | TraceEvent::Observed(time, node, RaftNote::SnapshotRestored { index, .. }) => {
                (*time, *node, *index)
            }
            _ => continue,
        };
        applied.insert(node, index);
        if let Some(&(from, target)) = recovering.get(&node) {
            if index >= target {
                recovering.remove(&node);
                total += time.ticks() as i64 - from;
            }
        }
    }
    (!missing && recovering.is_empty()).then_some(total)
}

/// ADR-0035: the messages handed to a link slower than the topology's fastest link; a message with no link counts in
/// neither.
pub fn far_messages(trace: &[TraceEvent<Raft>], topology: &Topology) -> Result<i64> {
    let fastest = topology
        .links()
        .iter()
        .map(|link| link.latency_ticks())
        .min()
        .unwrap_or(0);
    let mut far = 0;
    for event in trace {
        if let TraceEvent::Sent(_, message) = event {
            let latency = topology
                .latency(message.source(), message.destination())?
                .unwrap_or(fastest);
            if latency > fastest {
                far += 1;
            }
        }
    }
    Ok(far)
}

/// The fastest rate over the slowest, per thousand, rounded up.
fn spread_of(rates: &BTreeMap<NodeId, i64>) -> i64 {
    let fastest = rates.values().copied().max().unwrap_or(1000);
    let slowest = rates.values().copied().min().unwrap_or(1000);
    (1000 * fastest + slowest - 1).div_euclid(slowest)
}

/// ADR-0022: for each client, its writes in the order it issued them, each at the index of its first execution; a
/// write counts when a write issued after it was first executed at a lower index.
fn reordered(cluster: &RaftCluster, client_entries: &BTreeMap<i64, ClientEntry>) -> i64 {
    let mut first_execution: BTreeMap<(NodeId, &str), i64> = BTreeMap::new();
    for (index, entry) in client_entries {
        if entry.executed {
            first_execution
                .entry((entry.request.client(), entry.command.as_str()))
                .or_insert(*index);
        }
    }
    let mut reordered = 0;
    for (id, client) in cluster.clients() {
        let mut earliest_later = i64::MAX;
        for write in client.commands().iter().rev() {
            let Some(&index) = first_execution.get(&(id, *write)) else {
                continue;
            };
            if index > earliest_later {
                reordered += 1;
            }
            earliest_later = earliest_later.min(index);
        }
    }
    reordered
}

/// A client command or scenario input: not a no-op, a configuration entry, a registration, or a keep-alive.
fn is_command(command: &str, configuration: bool) -> bool {
    command != NOOP && !configuration && is_client_command(command)
}

/// Neither a registration nor a keep-alive (ADR-0023): what a client asks to run.
fn is_client_command(command: &str) -> bool {
    command != REGISTER && command != KEEPALIVE
}

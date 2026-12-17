//! The client measures the `pipeline`, `readers`, and `sessions` demos print (ADR-0022, ADR-0023), as Java's `RunMetrics` computes them:
//! when the clients finished, how many writes completed, extra executions, writes executed out of order, the largest
//! session, and the busiest server's messages. The rest of `RunMetrics` comes with the experiment runner (ADR-0041).

use crate::consensus::{RaftBody, RaftCluster, RaftNote, RequestId, KEEPALIVE, REGISTER};
use crate::error::Result;
use crate::network::TraceEvent;
use std::collections::BTreeMap;

/// The first applied note of each client command's index: its request and command, and whether it ran.
struct ClientEntry {
    request: RequestId,
    command: String,
    executed: bool,
}

/// Neither a registration nor a keep-alive (ADR-0023): what a client asks to run.
fn is_client_command(command: &str) -> bool {
    command != REGISTER && command != KEEPALIVE
}

fn client_entries(cluster: &RaftCluster) -> BTreeMap<i64, ClientEntry> {
    let mut entries = BTreeMap::new();
    for event in cluster.network().trace() {
        if let TraceEvent::Observed(
            _,
            _,
            RaftNote::Applied {
                index,
                command,
                request: Some(request),
                duplicate,
                expired,
                ..
            },
        ) = event
        {
            if is_client_command(command) {
                entries.entry(*index).or_insert_with(|| ClientEntry {
                    request: *request,
                    command: command.clone(),
                    executed: !*duplicate && !*expired,
                });
            }
        }
    }
    entries
}

/// The writes clients observed complete.
pub fn completed(cluster: &RaftCluster) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .filter(|event| {
            matches!(
                event,
                TraceEvent::Observed(_, _, RaftNote::CommandCompleted { .. })
            )
        })
        .count()
}

/// The tick of the last completion once every client operation completed, a write or a read; none otherwise.
pub fn finish(cluster: &RaftCluster) -> Option<u64> {
    let mut done = 0;
    let mut last = 0;
    for event in cluster.network().trace() {
        if let TraceEvent::Observed(
            time,
            _,
            RaftNote::CommandCompleted { .. } | RaftNote::QueryAnswered(_),
        ) = event
        {
            done += 1;
            last = last.max(time.ticks());
        }
    }
    let operations: usize = cluster
        .clients()
        .values()
        .map(|client| client.operations().len())
        .sum();
    (operations > 0 && done == operations).then_some(last)
}

/// Executions beyond the first of each client command, identified by client and command text.
pub fn duplicates(cluster: &RaftCluster) -> i64 {
    let mut executions: BTreeMap<String, i64> = BTreeMap::new();
    for entry in client_entries(cluster)
        .values()
        .filter(|entry| entry.executed)
    {
        *executions
            .entry(format!("{} {}", entry.request.client(), entry.command))
            .or_default() += 1;
    }
    executions.values().map(|n| n - 1).sum()
}

/// Writes first executed at a higher index than a write their client issued after them.
pub fn reordered(cluster: &RaftCluster) -> i64 {
    let mut first_execution: BTreeMap<String, i64> = BTreeMap::new();
    for (index, entry) in client_entries(cluster) {
        if entry.executed {
            first_execution
                .entry(format!("{} {}", entry.request.client(), entry.command))
                .or_insert(index);
        }
    }
    let mut reordered = 0;
    for (client, state) in cluster.clients() {
        let mut earliest_later = i64::MAX;
        for write in state.commands().iter().rev() {
            let Some(&index) = first_execution.get(&format!("{client} {write}")) else {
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

/// The most numbers any server's session keeps.
pub fn session_size(cluster: &RaftCluster) -> Result<usize> {
    let mut largest = 0;
    for member in cluster.members() {
        largest = largest.max(cluster.node(member)?.largest_session());
    }
    Ok(largest)
}

/// The messages each node sent and received.
fn traffic(cluster: &RaftCluster) -> BTreeMap<crate::core::NodeId, i64> {
    let mut traffic = BTreeMap::new();
    for event in cluster.network().trace() {
        match event {
            TraceEvent::Sent(_, message) => *traffic.entry(message.source()).or_default() += 1,
            TraceEvent::Delivered(_, message) => {
                *traffic.entry(message.destination()).or_default() += 1
            }
            _ => {}
        }
    }
    traffic
}

/// The busiest server, the lowest on a tie, and its messages sent and received.
pub fn busiest(cluster: &RaftCluster) -> (crate::core::NodeId, i64) {
    let traffic = traffic(cluster);
    let count = |node| traffic.get(&node).copied().unwrap_or(0);
    let members = cluster.members();
    let mut busiest = members[0];
    for server in members {
        if count(server) > count(busiest) {
            busiest = server;
        }
    }
    (busiest, count(busiest))
}

/// Registrations applied as new sessions (ADR-0023): the distinct indexes of applied `register` entries that are not
/// copies of an earlier one.
pub fn registrations(cluster: &RaftCluster) -> usize {
    applied_registrations(cluster, false)
}

/// Registrations applied as copies of an earlier one (ADR-0030): the distinct indexes of applied `register` entries
/// a retried registration's number named again.
pub fn duplicate_registrations(cluster: &RaftCluster) -> usize {
    applied_registrations(cluster, true)
}

fn applied_registrations(cluster: &RaftCluster, copies: bool) -> usize {
    let mut indexes = std::collections::BTreeSet::new();
    for event in cluster.network().trace() {
        if let TraceEvent::Observed(
            _,
            _,
            RaftNote::Applied {
                index,
                command,
                duplicate,
                ..
            },
        ) = event
        {
            if command == REGISTER && *duplicate == copies {
                indexes.insert(*index);
            }
        }
    }
    indexes.len()
}

/// The distinct sessions servers evicted to stay within the bound (ADR-0030).
pub fn sessions_evicted(cluster: &RaftCluster) -> usize {
    let mut sessions = std::collections::BTreeSet::new();
    for event in cluster.network().trace() {
        if let TraceEvent::Observed(
            _,
            _,
            RaftNote::SessionExpired {
                session,
                evicted: true,
                ..
            },
        ) = event
        {
            sessions.insert(*session);
        }
    }
    sessions.len()
}

/// The most sessions any member, spares and removed servers included, ever held open at once (ADR-0030).
pub fn sessions_peak(cluster: &RaftCluster) -> Result<usize> {
    let mut peak = 0;
    for member in cluster.members() {
        peak = peak.max(cluster.node(member)?.peak_sessions());
    }
    Ok(peak)
}

/// The times a client heard that its session had expired (ADR-0023, counted for ADR-0030).
pub fn sessions_lost(cluster: &RaftCluster) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .filter(|event| {
            matches!(
                event,
                TraceEvent::Observed(_, _, RaftNote::SessionLost { .. })
            )
        })
        .count()
}

/// The distinct sessions servers expired (ADR-0023).
pub fn sessions_expired(cluster: &RaftCluster) -> usize {
    let mut sessions = std::collections::BTreeSet::new();
    for event in cluster.network().trace() {
        if let TraceEvent::Observed(_, _, RaftNote::SessionExpired { session, .. }) = event {
            sessions.insert(*session);
        }
    }
    sessions.len()
}

/// Replies sent for requests in an expired session (ADR-0023).
pub fn expired_replies(cluster: &RaftCluster) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .filter(|event| {
            matches!(event, TraceEvent::Sent(_, message)
                if matches!(message.body(), RaftBody::ClientReply { expired: true, .. }))
        })
        .count()
}

/// The most sessions any member keeps open at the end (ADR-0023).
pub fn sessions_live(cluster: &RaftCluster) -> Result<usize> {
    let mut live = 0;
    for member in cluster.members() {
        live = live.max(cluster.node(member)?.live_sessions());
    }
    Ok(live)
}

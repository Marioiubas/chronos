//! v1.25 demonstration (ADR-0036) of reads that follow what a client has seen. Five servers and four clients on the
//! next nodes; client `c` writes its own key (`a`, `b`, `c`, `d`) six times, `key=1` .. `key=6`, and reads it back
//! after each write. In `read-index` the clients read at the leader; in `follower` and `serializable` client `c`
//! reads first at server `c`, which asks the leader for a read index or, serializably, answers from its own state.
//! With `seen=on` each client tracks the highest index it has seen and sends it with every request, and a server
//! answers its reads only from a state at least that far. The summary counts the writes, the reads, those that
//! missed their client's own write or went back, the held reads, the stale ones, their ticks, when the clients
//! finished, and the busiest server's messages. Ported from `ReadBackScenario`.

use super::client_metrics;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    ClientPolicy, Mode, RaftClient, RaftCluster, RaftConfig, RaftNote, ReadMode, Reads,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-read-back";
/// The read modes the demo compares: at the leader, at a follower through a read index, and serializable.
pub const MODES: [ReadMode; 3] = [
    ReadMode::ReadIndex,
    ReadMode::Follower,
    ReadMode::Serializable,
];
pub const CLIENTS: i32 = 4;
pub const KEYS: [&str; 4] = ["a", "b", "c", "d"];
pub const WRITES: usize = 6;
pub const START: SimTime = SimTime::at(40);
/// Long enough for every read at a leader in the smaller region to finish at far 8 without faults (ADR-0035).
pub const HORIZON: SimTime = SimTime::at(500);
/// The readers demo's timeout (ADR-0022): the maximum election timeout.
const TIMEOUT: i64 = 40;
const MINIMUM_NODES: i32 = 3;

/// One of [`MODES`] by its label.
pub fn mode(label: &str) -> Result<ReadMode> {
    let mode = ReadMode::parse(label)?;
    if !MODES.contains(&mode) {
        return argument(format!(
            "The read-back demo compares read-index, follower, and serializable, not {label}"
        ));
    }
    Ok(mode)
}

/// A client's operations: `key=1`, `?key`, ... `key=6`, `?key`.
pub fn operations(key: &str) -> Vec<String> {
    (1..=WRITES)
        .flat_map(|write| [format!("{key}={write}"), format!("?{key}")])
        .collect()
}

/// The scenario's name: `read-back-MODE`, then `-seen` when the clients track what they have seen.
pub fn label(mode: ReadMode, seen: bool) -> String {
    format!(
        "read-back-{}{}",
        mode.label(),
        if seen { "-seen" } else { "" }
    )
}

/// A finished run: the cluster, its event count, and the clients.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub clients: Vec<NodeId>,
}

/// Runs on `nodes` servers linked by `mesh`: one latency for every link, or regions (ADR-0035).
pub fn run(
    mode: ReadMode,
    seen: bool,
    nodes: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Run> {
    if nodes < MINIMUM_NODES {
        return argument(format!(
            "{NAME} needs at least {MINIMUM_NODES} nodes, not {nodes}"
        ));
    }
    if !MODES.contains(&mode) {
        return argument(format!(
            "{NAME} compares read-index, follower, and serializable, not {}",
            mode.label()
        ));
    }
    let servers: Vec<NodeId> = (1..=nodes as u32).map(NodeId::of).collect();
    let mut clients = BTreeMap::new();
    for client in 1..=CLIENTS {
        let mut policy =
            ClientPolicy::of(Mode::ExactlyOnce, START.ticks() as i64, TIMEOUT)?.with_seen(seen)?;
        if mode.reads_at_home() {
            policy = policy.reading_at_in(servers[((client - 1) % nodes) as usize], mode)?;
        }
        let operations = operations(KEYS[(client - 1) as usize]);
        let operations: Vec<&str> = operations.iter().map(String::as_str).collect();
        clients.insert(
            NodeId::of((nodes + client) as u32),
            RaftClient::new(&servers, &operations, policy)?,
        );
    }
    let ids = clients.keys().copied().collect();
    let mut cluster = RaftCluster::with_clients(
        raft::topology(mesh, nodes, CLIENTS)?,
        config,
        conditions,
        clients,
    )?;
    let events = cluster.network_mut().run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        clients: ids,
    })
}

/// The trace, per-node states, and a summary: writes, reads, what they missed, latency, and the busiest server.
pub fn render(
    mode: ReadMode,
    seen: bool,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(mode, seen, NODES, mesh, config, conditions)?;
    let cluster = &run.cluster;
    let scenario = raft::name(&format!("raft-{}", label(mode, seen)), &config, mesh);
    let mut lines = raft::body(&scenario, cluster, run.events)?;
    let reads = Reads::of(cluster.network().trace());
    let (busiest, messages) = client_metrics::busiest(cluster);
    let clients: Vec<String> = run.clients.iter().map(NodeId::to_string).collect();
    lines.push(format!(
        "# read-back mode={}{} clients=[{}] writes={}/{} reads={}/{} missed-own={} backward={} held={} stale={} \
         read-ticks={} finish={} busiest={busiest}:{messages} leaders={} converged={} {}",
        mode.label(),
        if seen { " seen=on" } else { "" },
        clients.join(", "),
        client_metrics::completed(cluster),
        CLIENTS as usize * WRITES,
        reads.len(),
        CLIENTS as usize * WRITES,
        reads.iter().filter(|read| read.missed_own_write()).count(),
        reads.iter().filter(|read| read.went_backward()).count(),
        held_reads(cluster),
        reads.iter().filter(|read| read.stale()).count(),
        reads.iter().map(|read| read.ticks()).sum::<i64>(),
        client_metrics::finish(cluster).map_or("none".to_string(), |tick| tick.to_string()),
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

/// The queries servers held below what their client had seen (ADR-0036).
pub fn held_reads(cluster: &RaftCluster) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .filter(|event| {
            matches!(
                event,
                TraceEvent::Observed(_, _, RaftNote::QueryHeld { .. })
            )
        })
        .count()
}

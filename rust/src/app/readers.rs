//! v1.11 demonstration (ADR-0022) of reads at followers. Five servers, a writer on the sixth node that writes `x=1`..
//! `x=4` from [`WRITES_FROM`], and three readers on the next nodes that each read `x` twelve times from
//! [`READS_FROM`], four reads at a time. In `read-index` the readers read at the leader; in `follower` reader `r`
//! reads first at server `r + 1` (n2, n3, n4), which asks the leader for a read index. The summary counts the reads,
//! the stale ones (none may be), their ticks, the read-index requests, and the busiest server's messages. Ported
//! from `ReadersScenario`; `serializable` (ADR-0035) comes with that milestone (ADR-0041).

use super::client_metrics;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    ClientPolicy, Mode, RaftBody, RaftClient, RaftCluster, RaftConfig, ReadMode, Reads,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, state, Result};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-readers";
pub const WRITES: [&str; 4] = ["x=1", "x=2", "x=3", "x=4"];
pub const READERS: i32 = 3;
pub const READS: usize = 12;
pub const WINDOW: i32 = 4;
pub const WRITES_FROM: SimTime = SimTime::at(40);
pub const READS_FROM: SimTime = SimTime::at(45);
pub const HORIZON: SimTime = SimTime::at(300);
const TIMEOUT: i64 = 40;
const MINIMUM_NODES: i32 = 3;
/// The modes the demo compares.
pub const ALL_MODES: [ReadMode; 3] = [
    ReadMode::ReadIndex,
    ReadMode::Follower,
    ReadMode::Serializable,
];

/// The mode a label names, among the demo's.
pub fn mode(label: &str) -> Result<ReadMode> {
    let mode = ReadMode::parse(label)?;
    if !ALL_MODES.contains(&mode) {
        return argument(format!(
            "The readers demo compares read-index, follower, and serializable, not {label}"
        ));
    }
    Ok(mode)
}

/// The modes this port runs: serializable reads (ADR-0035) come with their milestone (ADR-0041).
pub fn is_ported(mode: ReadMode) -> bool {
    mode != ReadMode::Serializable
}

/// A finished run: the cluster, its event count, the writer, and the readers.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub writer: NodeId,
    pub readers: Vec<NodeId>,
}

pub fn run(
    mode: ReadMode,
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
    if !ALL_MODES.contains(&mode) {
        return argument(format!(
            "{NAME} compares read-index, follower, and serializable, not {}",
            mode.label()
        ));
    }
    if !is_ported(mode) {
        return state(format!(
            "{NAME}-{} reads serializably (ADR-0035), which comes later (ADR-0041)",
            mode.label()
        ));
    }
    let servers: Vec<NodeId> = (1..=nodes as u32).map(NodeId::of).collect();
    let writer = NodeId::of(nodes as u32 + 1);
    let mut clients = BTreeMap::new();
    clients.insert(
        writer,
        RaftClient::new(
            &servers,
            &WRITES,
            ClientPolicy::of(Mode::ExactlyOnce, WRITES_FROM.ticks() as i64, TIMEOUT)?,
        )?,
    );
    let mut readers = Vec::new();
    for reader in 1..=READERS {
        let mut policy = ClientPolicy::of(Mode::ExactlyOnce, READS_FROM.ticks() as i64, TIMEOUT)?
            .with_window(WINDOW)?;
        if mode.reads_at_home() {
            policy = policy.reading_at(servers[(reader % nodes) as usize])?;
        }
        let id = NodeId::of((nodes + 1 + reader) as u32);
        readers.push(id);
        clients.insert(id, RaftClient::new(&servers, &["?x"; READS], policy)?);
    }
    let mut cluster = RaftCluster::with_clients(
        raft::topology(mesh, nodes, 1 + READERS)?,
        config,
        conditions,
        clients,
    )?;
    let events = cluster.network_mut().run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        writer,
        readers,
    })
}

/// The trace, per-node states, and the summary.
pub fn render(
    mode: ReadMode,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(mode, NODES, mesh, config, conditions)?;
    let cluster = &run.cluster;
    let scenario = raft::name(&format!("{NAME}-{}", mode.label()), &config, mesh);
    let mut lines = raft::body(&scenario, cluster, run.events)?;
    let reads = Reads::of(cluster.network().trace());
    let (busiest, messages) = client_metrics::busiest(cluster);
    let readers: Vec<String> = run.readers.iter().map(NodeId::to_string).collect();
    let readers = format!("[{}]", readers.join(", "));
    lines.push(format!(
        "# readers mode={} writer={} readers={} writes={}/{} reads={}/{} stale={} read-ticks={} \
         read-index-requests={} busiest={busiest}:{messages} leaders={} converged={} {}",
        mode.label(),
        run.writer,
        readers,
        client_metrics::completed(cluster),
        WRITES.len(),
        reads.len(),
        READERS as usize * READS,
        reads.iter().filter(|read| read.stale()).count(),
        reads.iter().map(|read| read.ticks()).sum::<i64>(),
        read_index_requests(cluster),
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

/// The read-index requests followers sent.
pub fn read_index_requests(cluster: &RaftCluster) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .filter(|event| {
            matches!(event, TraceEvent::Sent(_, message) if matches!(message.body(), RaftBody::ReadIndex { .. }))
        })
        .count()
}

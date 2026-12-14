//! v1.9 demonstration (ADR-0020) of a server that falls far behind (Ongaro 2014, chapter 5). Five servers and a
//! writer client on the node after them, handed a write every [`WRITE_EVERY`] ticks from [`WRITES_FROM`], cycling
//! over the four keys (`a=1`, `b=2`, `c=3`, `d=4`, `a=5`, ...), so the state stays at four keys while the log grows.
//! At [`CRASH_AT`] (or the first tick after with a leader) the server after the leader is crashed; it recovers
//! [`RECOVER_AFTER`] ticks later, and the run ends [`RUN_AFTER`] ticks after its recovery. Without snapshots the
//! leader sends it the missed entries in batches; with a snapshot threshold, the leader has discarded them and
//! installs its snapshot instead. Ported from `CatchUpScenario`; a key per write (`wide`), a bandwidth, chunks, and
//! the anchor (ADR-0034), whose summary also reports records and the catch-up, come with that milestone (ADR-0041).

use super::handover;
use super::partition;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    ClientPolicy, Mode, RaftBody, RaftClient, RaftCluster, RaftConfig, RaftNote,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, state, Result};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-catch-up";
pub const WRITES_FROM: SimTime = SimTime::at(40);
pub const WRITE_EVERY: i64 = 10;
pub const WRITES: i64 = 36;
pub const KEYS: [&str; 4] = ["a", "b", "c", "d"];
pub const CRASH_AT: SimTime = SimTime::at(60);
pub const RECOVER_AFTER: i64 = 240;
pub const RUN_AFTER: i64 = 140;
const TIMEOUT: i64 = 20;
/// The smallest cluster whose servers left after the crash are a majority.
pub const MINIMUM_NODES: i32 = 3;

/// A finished run: the cluster, its event count, the wait for a leader, the leader then, the server crashed, the
/// client, and when the server was crashed.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub delay: i64,
    pub leader: NodeId,
    pub crashed: NodeId,
    pub client: NodeId,
    pub crash_at: SimTime,
}

impl Run {
    pub fn recover_at(&self) -> Result<SimTime> {
        self.crash_at.plus(RECOVER_AFTER)
    }
}

/// The command of write `write`, counting from 0: `a=1`, `b=2`, ...
pub fn command(write: i64) -> String {
    format!(
        "{}={}",
        KEYS[(write % KEYS.len() as i64) as usize],
        write + 1
    )
}

/// Runs the phases in time order; each decision uses only the state reached so far.
pub fn run(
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
    let servers: Vec<NodeId> = (1..=nodes as u32).map(NodeId::of).collect();
    let client = NodeId::of(nodes as u32 + 1);
    let policy = ClientPolicy::of(Mode::ExactlyOnce, WRITES_FROM.ticks() as i64, TIMEOUT)?;
    let mut clients = BTreeMap::new();
    clients.insert(client, RaftClient::new(&servers, &[], policy)?);
    let mut cluster =
        RaftCluster::with_clients(raft::topology(mesh, nodes, 1)?, config, conditions, clients)?;
    for write in 0..WRITES {
        cluster.network_mut().schedule_input(
            WRITES_FROM.plus(write * WRITE_EVERY)?,
            client,
            RaftBody::ClientCommand {
                command: command(write),
            },
        )?;
    }
    let start =
        partition::run_to_first_leader(&mut cluster, CRASH_AT, CRASH_AT.plus(RECOVER_AFTER)?)?;
    let Some(leader) = cluster.current_leader() else {
        return state("No value present");
    };
    let position = servers
        .iter()
        .position(|&server| server == leader)
        .expect("the leader is a server");
    let crashed = servers[(position + 1) % servers.len()];
    let crash_at = start.at;
    let network = cluster.network_mut();
    network.schedule_crash(crash_at, crashed)?;
    let recover_at = crash_at.plus(RECOVER_AFTER)?;
    network.schedule_recover(recover_at, crashed)?;
    let events = start.events + network.run_until(recover_at.plus(RUN_AFTER)?, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        delay: start.delay(CRASH_AT),
        leader,
        crashed,
        client,
        crash_at,
    })
}

/// The trace, per-node states, and a summary: the crash, how the server caught up, and the monitor result.
pub fn render(
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(NODES, mesh, config, conditions)?;
    let cluster = &run.cluster;
    let mut lines = raft::body(&raft::name(NAME, &config, mesh), cluster, run.events)?;
    lines.push(format!(
        "# catch-up{} leader={} crash={}@{} recover={}@{} snapshots-taken={} installed={} entries-sent={} \
         max-log={} writes={}/{WRITES} leaders={} converged={} {}",
        if run.delay > 0 {
            format!(" delay={}", run.delay)
        } else {
            String::new()
        },
        run.leader,
        run.crashed,
        run.crash_at.ticks(),
        run.crashed,
        run.recover_at()?.ticks(),
        snapshots_taken(cluster),
        installs(cluster),
        entries_sent(cluster),
        max_log(cluster),
        handover::completed(cluster),
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

/// The snapshots servers took (Java's `SNAPSHOTS_TAKEN`).
pub fn snapshots_taken(cluster: &RaftCluster) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .filter(|event| {
            matches!(
                event,
                TraceEvent::Observed(_, _, RaftNote::SnapshotTaken { .. })
            )
        })
        .count()
}

/// The log entries AppendEntries messages carried when sent (Java's `ENTRIES_SENT`).
pub fn entries_sent(cluster: &RaftCluster) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .map(|event| match event {
            TraceEvent::Sent(_, message) => match message.body() {
                RaftBody::AppendEntries { entries, .. } => entries.len(),
                _ => 0,
            },
            _ => 0,
        })
        .sum()
}

/// The longest log a server keeps at the end, a crashed one's as its disk holds it (Java's `MAX_LOG`).
pub fn max_log(cluster: &RaftCluster) -> usize {
    cluster.logs().values().map(Vec::len).max().unwrap_or(0)
}

/// Each installed snapshot as `node@tick:index`; `none` without.
pub fn installs(cluster: &RaftCluster) -> String {
    let installs: Vec<String> = cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(time, node, RaftNote::SnapshotInstalled { index, .. }) => {
                Some(format!("{node}@{}:{index}", time.ticks()))
            }
            _ => None,
        })
        .collect();
    if installs.is_empty() {
        "none".to_string()
    } else {
        installs.join(",")
    }
}

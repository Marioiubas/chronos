//! v1.9 demonstration (ADR-0020) of a server that falls far behind (Ongaro 2014, chapter 5). Five servers and a
//! writer client on the node after them, handed a write every [`WRITE_EVERY`] ticks from [`WRITES_FROM`], cycling
//! over the four keys (`a=1`, `b=2`, `c=3`, `d=4`, `a=5`, ...), so the state stays at four keys while the log grows.
//! At [`CRASH_AT`] (or the first tick after with a leader) the server after the leader is crashed; it recovers
//! [`RECOVER_AFTER`] ticks later, and the run ends [`RUN_AFTER`] ticks after its recovery. Without snapshots the
//! leader sends it the missed entries in batches; with a snapshot threshold, the leader has discarded them and
//! installs its snapshot instead. Since v1.23 (ADR-0034) the writer may instead give each write a key of its own
//! (`k01=1`, `k02=2`, ...: `wide`), so the state grows with the log and a snapshot carries as many records as the
//! entries it replaces. Ported from `CatchUpScenario`.

use super::handover;
use super::partition;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    ClientPolicy, Mode, RaftBody, RaftClient, RaftCluster, RaftConfig, RaftNote,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, state, Result};
use crate::network::{Mesh, MessageBody, NetworkConditions, TraceEvent};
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

/// ADR-0034: the command of write `write` with a key per write: `k01=1`, `k02=2`, ...; two digits, so that a
/// snapshot's keys, in order, are the writes in order.
pub fn command_of(wide: bool, write: i64) -> String {
    if wide {
        format!("k{:02}={}", write + 1, write + 1)
    } else {
        command(write)
    }
}

/// The four keys' run; see [`run_wide`].
pub fn run(
    nodes: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Run> {
    run_wide(false, nodes, mesh, config, conditions)
}

/// Runs the phases in time order; each decision uses only the state reached so far. With `wide`, a key per write
/// (ADR-0034).
pub fn run_wide(
    wide: bool,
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
                command: command_of(wide, write),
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
/// With `wide`, a key per write; a run using any of v1.23's options (`wide`, a bandwidth, chunks, or the anchor)
/// also reports the records sent and the catch-up (ADR-0034).
pub fn render(
    wide: bool,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let sized =
        wide || conditions.bandwidth() > 0 || config.snapshot_chunk > 0 || config.snapshot_anchor;
    let run = run_wide(wide, NODES, mesh, config, conditions)?;
    let cluster = &run.cluster;
    let base = if wide {
        format!("{NAME}-wide")
    } else {
        NAME.to_string()
    };
    let mut lines = raft::body(&raft::name(&base, &config, mesh), cluster, run.events)?;
    let sizes = if sized {
        let (records, snapshot_records) = records_sent(cluster);
        format!(
            " records-sent={records} snapshot-records={snapshot_records} catch-up-ticks={}",
            catch_up_ticks(cluster).map_or_else(|| "none".to_string(), |ticks| ticks.to_string())
        )
    } else {
        String::new()
    };
    lines.push(format!(
        "# catch-up{} leader={} crash={}@{} recover={}@{} snapshots-taken={} installed={} entries-sent={} \
         max-log={}{sizes} writes={}/{WRITES} leaders={} converged={} {}",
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

/// ADR-0034: the records the messages handed to the network carried (Java's `RECORDS_SENT`), and those of
/// InstallSnapshot messages among them (`SNAPSHOT_RECORDS`).
pub fn records_sent(cluster: &RaftCluster) -> (i64, i64) {
    let mut records = 0;
    let mut snapshot_records = 0;
    for event in cluster.network().trace() {
        if let TraceEvent::Sent(_, message) = event {
            let payload = message.body().payload();
            records += payload;
            if matches!(message.body(), RaftBody::InstallSnapshot { .. }) {
                snapshot_records += payload;
            }
        }
    }
    (records, snapshot_records)
}

/// ADR-0034 (Java's `CATCH_UP_TICKS`): for each recovery of a member, the ticks until it applied the highest index
/// any server had applied when it recovered (its own snapshot restored counts), summed; `None` when one never got
/// there before its next crash or the end.
pub fn catch_up_ticks(cluster: &RaftCluster) -> Option<i64> {
    let members = cluster.members();
    let mut applied: BTreeMap<NodeId, i64> = BTreeMap::new();
    let mut recovering: BTreeMap<NodeId, (i64, i64)> = BTreeMap::new();
    let mut total = 0;
    let mut missing = false;
    for event in cluster.network().trace() {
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
    if missing || !recovering.is_empty() {
        None
    } else {
        Some(total)
    }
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

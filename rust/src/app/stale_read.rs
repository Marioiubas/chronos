//! v1.7 demonstration (ADR-0018) of a stale read: a reader cut off with the old leader. Five servers, a writer on the
//! sixth node, and a reader on the seventh (on other sizes, the two nodes after the servers). The writer writes
//! [`FIRST`] at [`WRITE_AT`], the reader reads `x` at [`READ_AT`]. At [`CUT_AT`] (or the first later tick with a
//! leader) the old leader and the reader are cut off; a tick later the writer writes [`SECOND`], which the majority
//! side commits under a new leader. Once the writer has seen it complete (or at [`DEADLINE`]), the reader reads again,
//! from the old leader: in `local` mode it answers at once from its stale state; in `read-index` mode it cannot
//! confirm its leadership, so the reader times out and finds the new leader after the heal. Ported from
//! `StaleReadScenario`.

use super::partition;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    ClientPolicy, Mode, RaftBody, RaftClient, RaftCluster, RaftConfig, RaftNote, ReadMode, Reads,
    READ_PREFIX,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, state, Result};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-stale-read";
const MINIMUM_NODES: i32 = 3;
pub const FIRST: &str = "x=1";
pub const SECOND: &str = "x=2";
pub const WRITE_AT: SimTime = SimTime::at(40);
pub const READ_AT: SimTime = SimTime::at(60);
pub const CUT_AT: SimTime = SimTime::at(80);
pub const DEADLINE: SimTime = SimTime::at(200);
pub const HEAL_AT: SimTime = SimTime::at(260);
pub const HORIZON: SimTime = SimTime::at(400);
const TIMEOUT: i64 = 20;
/// The modes this demo reads in: at the leader.
pub const MODES: [ReadMode; 2] = [ReadMode::Local, ReadMode::ReadIndex];

/// The read `?x`.
fn read() -> String {
    format!("{READ_PREFIX}x")
}

/// The mode with this label, if the demo reads in it.
pub fn mode(label: &str) -> Result<ReadMode> {
    let mode = ReadMode::parse(label)?;
    if !MODES.contains(&mode) {
        return argument(format!(
            "The stale-read demo reads at the leader: local or read-index, not {label}"
        ));
    }
    Ok(mode)
}

/// A finished run: the cluster, its event count, how many ticks the schedule waited for a leader, the old leader,
/// the two clients, and the tick of the second read.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub delay: i64,
    pub old_leader: NodeId,
    pub writer: NodeId,
    pub reader: NodeId,
    pub second_read_at: SimTime,
}

/// Runs the phases in time order; each decision uses only the state reached so far.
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
    if !MODES.contains(&mode) {
        return argument(format!(
            "{NAME} reads at the leader, not in mode {}",
            mode.label()
        ));
    }
    let servers: Vec<NodeId> = (1..=nodes as u32).map(NodeId::of).collect();
    let writer = NodeId::of(nodes as u32 + 1);
    let reader = NodeId::of(nodes as u32 + 2);
    let policy = |start: SimTime| {
        ClientPolicy::of(Mode::ExactlyOnce, start.ticks() as i64, TIMEOUT)?.with_reads(mode)
    };
    let read = read();
    let mut clients = BTreeMap::new();
    clients.insert(
        writer,
        RaftClient::new(&servers, &[FIRST], policy(WRITE_AT)?)?,
    );
    clients.insert(
        reader,
        RaftClient::new(&servers, &[read.as_str()], policy(READ_AT)?)?,
    );
    let mut cluster =
        RaftCluster::with_clients(raft::topology(mesh, nodes, 2)?, config, conditions, clients)?;
    let start = partition::run_to_first_leader(&mut cluster, CUT_AT, HORIZON)?;
    let mut events = start.events;
    let delay = start.delay(CUT_AT);
    let Some(old_leader) = cluster.current_leader() else {
        return state("No leader at the cut");
    };
    let network = cluster.network_mut();
    network.schedule_partition(start.at, &[old_leader, reader])?;
    network.schedule_input(
        start.at.plus(1)?,
        writer,
        RaftBody::ClientCommand {
            command: SECOND.to_string(),
        },
    )?;
    let mut tick = start.at;
    let deadline = DEADLINE.plus(delay)?;
    while tick < deadline && !completed(&cluster, SECOND) {
        tick = tick.plus(1)?;
        events += cluster.network_mut().run_until(tick, EVENT_BUDGET)?;
    }
    let second_read_at = tick.plus(1)?;
    let network = cluster.network_mut();
    network.schedule_input(
        second_read_at,
        reader,
        RaftBody::ClientCommand { command: read },
    )?;
    network.schedule_heal(HEAL_AT.plus(delay)?)?;
    events += network.run_until(HORIZON.plus(delay)?, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        delay,
        old_leader,
        writer,
        reader,
        second_read_at,
    })
}

/// The trace, per-node states, and a summary: the cut, the second read's tick, every answered read, and the
/// monitor result.
pub fn render(
    mode: ReadMode,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(mode, NODES, mesh, config, conditions)?;
    let scenario = raft::name(&format!("{NAME}-{}", mode.label()), &config, mesh);
    let mut lines = raft::body(&scenario, &run.cluster, run.events)?;
    lines.push(format!(
        "# stale-read mode={}{} cut={},{}@{} second-read={} reads={} leaders={} converged={} {}",
        mode.label(),
        if run.delay > 0 {
            format!(" delay={}", run.delay)
        } else {
            String::new()
        },
        run.old_leader,
        run.reader,
        CUT_AT.ticks() as i64 + run.delay,
        run.second_read_at.ticks(),
        reads(&run.cluster),
        raft::leaders(&run.cluster),
        if run.cluster.converged()? {
            "yes"
        } else {
            "no"
        },
        raft::invariants_text(&run.cluster)?
    ));
    Ok(lines)
}

/// Each answered read as `key=value@index:invokedAt-answeredAt`, with `:stale` for a stale one; `none` without any.
pub fn reads(cluster: &RaftCluster) -> String {
    let outcomes = Reads::of(cluster.network().trace());
    if outcomes.is_empty() {
        return "none".to_string();
    }
    outcomes
        .iter()
        .map(|outcome| {
            format!(
                "{}={}@{}:{}-{}{}",
                outcome.read.key,
                outcome.read.value.as_deref().unwrap_or("null"),
                outcome.read.index,
                outcome.read.invoked_at,
                outcome.answered_at.ticks(),
                if outcome.stale() { ":stale" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Whether some client observed `command` complete.
pub fn completed(cluster: &RaftCluster, command: &str) -> bool {
    cluster.network().trace().iter().any(|event| {
        matches!(event, TraceEvent::Observed(_, _, RaftNote::CommandCompleted { command: done, .. }) if done == command)
    })
}

//! v1.27 demonstration (ADR-0038) of disk faults: five servers with a disk of [`DISK`] unless the options name one,
//! and an exactly-once client on a sixth node writing `x=1` to `x=6` from tick 40. Every server loses power one tick
//! after the leader applies the third write ([`Variant::Writes`]) or after the first leader is observed
//! ([`Variant::Election`]), and gets it back [`OFF`] ticks later; the run ends at [`HORIZON`]. A server restarts from
//! what its disk held: with the rule that it persists before it answers nothing acknowledged is lost, and answering
//! first it can forget a vote or an entry it has already promised. Ported from `PowerLossScenario`.

use super::client::{self, COMMANDS, START_AT, TIMEOUT};
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{ClientPolicy, Mode, RaftClient, RaftCluster, RaftConfig, RaftNote};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-power-loss";
/// A majority must survive the restart with every committed entry, so a cluster of 3 at least.
const MINIMUM_NODES: i32 = 3;
/// The demo's disk: ticks from a server's first unsynced write to the sync that makes it durable.
pub const DISK: i32 = 4;
/// Ticks without power.
pub const OFF: i64 = 20;
const DEADLINE: SimTime = SimTime::at(150);
pub const HORIZON: SimTime = SimTime::at(300);
/// The command whose application by the leader cuts the power in [`Variant::Writes`]: the third.
const CUT_COMMAND: usize = 2;

/// The moment after which the power fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Writes,
    Election,
}

impl Variant {
    pub const ALL: [Variant; 2] = [Variant::Writes, Variant::Election];

    pub fn label(self) -> &'static str {
        match self {
            Variant::Writes => "writes",
            Variant::Election => "election",
        }
    }

    pub fn parse(text: &str) -> Result<Variant> {
        Variant::ALL
            .into_iter()
            .find(|variant| variant.label() == text)
            .map_or_else(
                || argument(format!("Expected writes or election but got {text}")),
                Ok,
            )
    }
}

/// A finished run: the cluster, its event count, the client's node, and the ticks the power failed and returned.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub client: NodeId,
    pub off: SimTime,
    pub on: SimTime,
}

/// The configuration with the demo's disk unless it names one.
pub fn with_disk(config: RaftConfig) -> Result<RaftConfig> {
    if config.disk_delay > 0 {
        return Ok(config);
    }
    RaftConfig {
        disk_delay: DISK,
        ..config
    }
    .checked()
}

/// Runs the phases in time order on `mesh`; each decision uses only the state reached so far.
pub fn run(
    variant: Variant,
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
    let policy = ClientPolicy::of(Mode::ExactlyOnce, START_AT.ticks() as i64, TIMEOUT)?;
    let mut clients = BTreeMap::new();
    clients.insert(client, RaftClient::new(&servers, &COMMANDS, policy)?);
    let mut cluster = RaftCluster::with_clients(
        raft::topology(mesh, nodes, 1)?,
        with_disk(config)?,
        conditions,
        clients,
    )?;
    let mut events = 0;
    let mut tick = SimTime::ZERO;
    while tick < DEADLINE && !reached(variant, &cluster) {
        tick = tick.plus(1)?;
        events += cluster.network_mut().run_until(tick, EVENT_BUDGET)?;
    }
    let off = tick.plus(1)?;
    let on = off.plus(OFF)?;
    for &server in &servers {
        cluster.network_mut().schedule_crash(off, server)?;
        cluster.network_mut().schedule_recover(on, server)?;
    }
    events += cluster.network_mut().run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        client,
        off,
        on,
    })
}

/// Whether the variant's moment has come: the third command applied by a leader, or a leader observed.
fn reached(variant: Variant, cluster: &RaftCluster) -> bool {
    match variant {
        Variant::Election => cluster.current_leader().is_some(),
        Variant::Writes => cluster.network().trace().iter().any(|event| {
            matches!(
                event,
                TraceEvent::Observed(_, node, RaftNote::Applied { command, .. })
                    if command == COMMANDS[CUT_COMMAND] && cluster.current_leader() == Some(*node)
            )
        }),
    }
}

/// The trace, per-node states, and a summary: the power cut, the writes lost, each command's fate, the monitor.
pub fn render(
    variant: Variant,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(variant, NODES, mesh, config, conditions)?;
    let used = *run.cluster.config();
    let scenario = raft::name(&format!("{NAME}-{}", variant.label()), &used, mesh);
    let mut lines = raft::body(&scenario, &run.cluster, run.events)?;
    let fates: Vec<String> = COMMANDS
        .iter()
        .map(|command| {
            format!(
                "{command}:{}:executed={}",
                client::outcome(&run.cluster, command),
                client::executions(&run.cluster, command)
            )
        })
        .collect();
    lines.push(format!(
        "# power-loss variant={} disk={} persist={}{} off={} on={} lost={} acknowledged={} commands={} leaders={} \
         converged={} {}",
        variant.label(),
        used.disk_delay,
        if used.persist_later { "later" } else { "first" },
        if used.torn_writes { " torn=on" } else { "" },
        run.off.ticks(),
        run.on.ticks(),
        lost(&run.cluster),
        acknowledged(&run.cluster),
        fates.join(","),
        raft::leaders(&run.cluster),
        if run.cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(&run.cluster)?
    ));
    Ok(lines)
}

/// Each server's writes lost at the restart, as `n1:2,n3:5`, or `none`.
pub fn lost(cluster: &RaftCluster) -> String {
    let mut lost: BTreeMap<NodeId, i64> = BTreeMap::new();
    for event in cluster.network().trace() {
        if let TraceEvent::Observed(_, node, RaftNote::DiskRestored { lost: count, .. }) = event {
            if *count > 0 {
                *lost.entry(*node).or_default() += count;
            }
        }
    }
    if lost.is_empty() {
        return "none".to_string();
    }
    lost.iter()
        .map(|(node, count)| format!("{node}:{count}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// How many commands the client heard succeed.
pub fn acknowledged(cluster: &RaftCluster) -> usize {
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

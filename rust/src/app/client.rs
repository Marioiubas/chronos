//! v1.5 demonstration (ADR-0016) of the case in Ongaro's dissertation, §6.3: a leader commits a client's command and
//! crashes before answering. Five servers and a client on a sixth node (on other sizes, the node after the servers);
//! the client sends [`COMMANDS`] from [`START_AT`]. At the first tick at which a majority of servers stores the third
//! command, the leader is crashed one tick later, before the followers' acknowledgements reach it. (If that has not
//! happened by [`CRASH_DEADLINE`], whichever node leads then is crashed one tick later.) The new leader must hold the
//! entry, commits it, and stays silent, so the client times out and retries, in its [`Mode`]. Ported from
//! `ClientScenario`.

use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{ClientPolicy, Mode, RaftClient, RaftCluster, RaftConfig, RaftNote};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::{BTreeMap, BTreeSet};

pub const NAME: &str = "raft-client";
/// The survivors of the crashed leader must still be a majority.
const MINIMUM_NODES: i32 = 3;
pub const COMMANDS: [&str; 6] = ["x=1", "x=2", "x=3", "x=4", "x=5", "x=6"];
/// The command whose leader is crashed: the third.
const CRASH_COMMAND: usize = 2;
pub const START_AT: SimTime = SimTime::at(40);
pub const TIMEOUT: i64 = 20;
const CRASH_DEADLINE: SimTime = SimTime::at(150);
pub const HORIZON: SimTime = SimTime::at(300);

/// A finished run: the cluster, its event count, the client's node, and the crashed leader and tick, if any.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub client: NodeId,
    pub crashed: Option<NodeId>,
    pub crash_at: SimTime,
}

/// Runs the phases in time order; each decision uses only the state reached so far. Every link, the client's
/// included, has the mesh's latency, or the servers sit in its regions (ADR-0035).
pub fn run(
    mode: Mode,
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
    let policy = ClientPolicy::of(mode, START_AT.ticks() as i64, TIMEOUT)?;
    let mut clients = BTreeMap::new();
    clients.insert(client, RaftClient::new(&servers, &COMMANDS, policy)?);
    let mut cluster =
        RaftCluster::with_clients(raft::topology(mesh, nodes, 1)?, config, conditions, clients)?;
    let mut events = cluster.network_mut().run_until(START_AT, EVENT_BUDGET)?;
    let mut tick = START_AT;
    while tick < CRASH_DEADLINE && !stored_on_majority(&cluster, COMMANDS[CRASH_COMMAND])? {
        tick = tick.plus(1)?;
        events += cluster.network_mut().run_until(tick, EVENT_BUDGET)?;
    }
    let crash_at = tick.plus(1)?;
    let leader = cluster.current_leader();
    if let Some(id) = leader {
        cluster.network_mut().schedule_crash(crash_at, id)?;
    }
    events += cluster.network_mut().run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        client,
        crashed: leader,
        crash_at,
    })
}

/// The trace, per-node states, and a summary: the crash, each command's fate, and the monitor result.
pub fn render(
    mode: Mode,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(mode, NODES, mesh, config, conditions)?;
    let scenario = raft::name(&format!("{NAME}-{}", mode.label()), &config, mesh);
    let mut lines = raft::body(&scenario, &run.cluster, run.events)?;
    let fates: Vec<String> = COMMANDS
        .iter()
        .map(|command| {
            format!(
                "{command}:{}:executed={}",
                outcome(&run.cluster, command),
                executions(&run.cluster, command)
            )
        })
        .collect();
    let crash = match run.crashed {
        Some(id) => format!("{id}@{}", run.crash_at.ticks()),
        None => "none".to_string(),
    };
    lines.push(format!(
        "# client {} mode={} crash={crash} commands={} leaders={} converged={} {}",
        run.client,
        mode.label(),
        fates.join(","),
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

/// `completed`, `abandoned`, or `pending` (no answer by the horizon), from the client's observations.
pub fn outcome(cluster: &RaftCluster, command: &str) -> &'static str {
    for event in cluster.network().trace() {
        match event {
            TraceEvent::Observed(_, _, RaftNote::CommandCompleted { command: done, .. })
                if done == command =>
            {
                return "completed";
            }
            TraceEvent::Observed(_, _, RaftNote::CommandAbandoned { command: given_up })
                if given_up == command =>
            {
                return "abandoned";
            }
            _ => {}
        }
    }
    "pending"
}

/// How many distinct log indexes executed the command (ignored duplicates, and requests in expired sessions, excluded).
pub fn executions(cluster: &RaftCluster, command: &str) -> usize {
    let mut executed: BTreeMap<i64, bool> = BTreeMap::new();
    for event in cluster.network().trace() {
        if let TraceEvent::Observed(
            _,
            _,
            RaftNote::Applied {
                index,
                command: applied,
                request: Some(_),
                duplicate,
                expired,
                ..
            },
        ) = event
        {
            if applied == command {
                executed.entry(*index).or_insert(!duplicate && !expired);
            }
        }
    }
    executed.values().filter(|&&ran| ran).count()
}

/// True when a majority of members (more than half) store an entry with this command. A member whose snapshot covers
/// an index where the command was applied stores it too (ADR-0020): a snapshot covers only applied entries, so its log
/// no longer holds them.
pub fn stored_on_majority(cluster: &RaftCluster, command: &str) -> Result<bool> {
    let applied_at: BTreeSet<i64> = cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(
                _,
                _,
                RaftNote::Applied {
                    index,
                    command: applied,
                    ..
                },
            ) if applied == command => Some(*index),
            _ => None,
        })
        .collect();
    let members = cluster.members();
    let mut storing = 0;
    for &member in &members {
        let node = cluster.node(member)?;
        let in_log = node.log().iter().any(|entry| entry.command() == command);
        let in_snapshot = applied_at
            .first()
            .is_some_and(|&first| first <= node.snapshot_index());
        if in_log || in_snapshot {
            storing += 1;
        }
    }
    Ok(storing * 2 > members.len())
}

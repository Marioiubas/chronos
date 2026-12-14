//! v1.2 demonstration (ADR-0013): at tick 80 the leader is cut off alone from the others (with no leader then, the
//! schedule starts at the first tick with one, as in the partition demo). A client sends the old leader a command
//! every 10 ticks from tick 90, eight in all; the other side gets one command at tick 150; at tick 170 the network
//! heals. Without CheckQuorum the old leader accepts every command and can commit none. Ported from
//! `StaleLeaderScenario`.

use super::partition::{self, Sent};
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{RaftCluster, RaftConfig, RaftNote};
use crate::core::{NodeId, SimTime};
use crate::error::Result;
use crate::network::{Mesh, NetworkConditions, TraceEvent};

pub const NAME: &str = "raft-stale-leader";
/// The side without the old leader must be a majority.
const MINIMUM_NODES: i32 = 3;
pub const CUT_AT: SimTime = SimTime::at(80);
const FIRST_COMMAND_AT: SimTime = SimTime::at(90);
const COMMAND_INTERVAL: i64 = 10;
const COMMANDS: i64 = 8;
const SIDE_COMMAND_AT: SimTime = SimTime::at(150);
pub const HEAL_AT: SimTime = SimTime::at(170);
pub const HORIZON: SimTime = SimTime::at(300);

/// A finished run: the cluster, its event count, the wait for a leader, the old leader, and the commands.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub delay: i64,
    pub old_leader: NodeId,
    pub sent: Vec<Sent>,
}

/// Runs the phases in time order; each decision uses only the state reached so far.
pub fn run(
    nodes: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Run> {
    let mut cluster = raft::cluster(NAME, nodes, MINIMUM_NODES, mesh, config, conditions)?;
    let start = partition::run_to_first_leader(&mut cluster, CUT_AT, HORIZON)?;
    let mut events = start.events;
    let delay = start.delay(CUT_AT);
    let old_leader = cluster
        .current_leader()
        .expect("the run stopped at a tick with a leader");
    let others: Vec<NodeId> = cluster
        .members()
        .into_iter()
        .filter(|&id| id != old_leader)
        .collect();
    cluster
        .network_mut()
        .schedule_partition(start.at, &[old_leader])?;
    let mut sent = Vec::new();
    let side_at = SIDE_COMMAND_AT.plus(delay)?;
    for i in 0..COMMANDS {
        let at = FIRST_COMMAND_AT.plus(delay + i * COMMAND_INTERVAL)?;
        events += cluster.network_mut().run_until(at, EVENT_BUDGET)?;
        sent.push(partition::send(
            &mut cluster,
            &format!("x={}", i + 1),
            old_leader,
            at,
        )?);
        if at == side_at {
            let target = cluster.current_leader_among(&others)?.unwrap_or(others[0]);
            sent.push(partition::send(&mut cluster, "y=1", target, at)?);
        }
    }
    cluster.network_mut().schedule_heal(HEAL_AT.plus(delay)?)?;
    events += cluster
        .network_mut()
        .run_until(HORIZON.plus(delay)?, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        delay,
        old_leader,
        sent,
    })
}

/// The trace, per-node states, and a summary: each command's outcome, the leaders, and the monitor result.
pub fn render(
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(NODES, mesh, config, conditions)?;
    let mut lines = raft::body(&raft::name(NAME, &config, mesh), &run.cluster, run.events)?;
    let commands: Vec<String> = run.sent.iter().map(Sent::to_string).collect();
    let outcomes: Vec<String> = run
        .sent
        .iter()
        .map(|sent| format!("{}:{}", sent.command, outcome(&run.cluster, &sent.command)))
        .collect();
    lines.push(format!(
        "# stale-leader{} old-leader={} commands={} outcome={} leaders={} converged={} {}",
        if run.delay > 0 {
            format!(" delay={}", run.delay)
        } else {
            String::new()
        },
        run.old_leader,
        commands.join(","),
        outcomes.join(","),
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

/// `applied`, `rejected` (the client was told), or `lost` (accepted, never applied).
pub fn outcome(cluster: &RaftCluster, command: &str) -> &'static str {
    if partition::applied(cluster, command) {
        return "applied";
    }
    let rejected = cluster.network().trace().iter().any(|event| {
        matches!(event, TraceEvent::Observed(_, _, RaftNote::CommandRejected { command: refused, .. })
            if refused == command)
    });
    if rejected {
        "rejected"
    } else {
        "lost"
    }
}

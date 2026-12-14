//! v0.4 demonstration (ADR-0009): a client sends three commands, each to whichever node leads when it is sent (n1 if
//! none does, which then rejects it visibly). A follower crashes between the first and second command, recovers
//! later, and catches up from the leader. Ported from `ReplicationScenario`.

use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{RaftBody, RaftCluster, RaftConfig};
use crate::core::{NodeId, SimTime};
use crate::error::Result;
use crate::network::{Mesh, NetworkConditions};

pub const NAME: &str = "raft-replication";
/// With one follower down, the leader and the others must still be a majority.
const MINIMUM_NODES: i32 = 3;
const COMMANDS: [&str; 3] = ["x=1", "y=2", "x=3"];
const COMMAND_TIMES: [SimTime; 3] = [SimTime::at(60), SimTime::at(80), SimTime::at(90)];
pub const CRASH_AT: SimTime = SimTime::at(75);
pub const RECOVER_AT: SimTime = SimTime::at(120);
pub const HORIZON: SimTime = SimTime::at(200);

/// A finished run: the cluster, its event count, each command's target node, and the crashed follower.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub targets: Vec<NodeId>,
    pub follower: NodeId,
}

/// Runs the phases in time order; each decision uses only the state reached so far.
pub fn run(
    nodes: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Run> {
    let mut cluster = raft::cluster(NAME, nodes, MINIMUM_NODES, mesh, config, conditions)?;
    let mut targets = Vec::new();
    let mut events = cluster
        .network_mut()
        .run_until(COMMAND_TIMES[0], EVENT_BUDGET)?;
    targets.push(send(&mut cluster, 0)?);
    events += cluster.network_mut().run_until(CRASH_AT, EVENT_BUDGET)?;
    let leader = cluster.current_leader().unwrap_or(NodeId::of(1));
    let follower = cluster
        .members()
        .into_iter()
        .find(|&id| id != leader)
        .expect("a cluster of at least three nodes has a follower");
    cluster.network_mut().schedule_crash(CRASH_AT, follower)?;
    events += cluster
        .network_mut()
        .run_until(COMMAND_TIMES[1], EVENT_BUDGET)?;
    targets.push(send(&mut cluster, 1)?);
    events += cluster
        .network_mut()
        .run_until(COMMAND_TIMES[2], EVENT_BUDGET)?;
    targets.push(send(&mut cluster, 2)?);
    cluster
        .network_mut()
        .schedule_recover(RECOVER_AT, follower)?;
    events += cluster.network_mut().run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        targets,
        follower,
    })
}

/// The trace, per-node states, and a replication summary with the invariant result.
pub fn render(
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(NODES, mesh, config, conditions)?;
    let mut lines = raft::body(&raft::name(NAME, &config, mesh), &run.cluster, run.events)?;
    let sent: Vec<String> = COMMANDS
        .iter()
        .zip(&run.targets)
        .zip(COMMAND_TIMES)
        .map(|((command, target), at)| format!("{command}@{target}@{}", at.ticks()))
        .collect();
    lines.push(format!(
        "# replicate commands={} crash={}@{} recover={}@{} leaders={} converged={} {}",
        sent.join(","),
        run.follower,
        CRASH_AT.ticks(),
        run.follower,
        RECOVER_AT.ticks(),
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

/// Hands command `i` to the current leader (or n1) at its time; returns the target.
fn send(cluster: &mut RaftCluster, i: usize) -> Result<NodeId> {
    let target = cluster.current_leader().unwrap_or(NodeId::of(1));
    cluster.network_mut().schedule_input(
        COMMAND_TIMES[i],
        target,
        RaftBody::ClientCommand {
            command: COMMANDS[i].to_string(),
        },
    )?;
    Ok(target)
}

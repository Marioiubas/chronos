//! v0.4 demonstration of EXP-0002 (ADR-0009): at tick 80 the five nodes split 2/3 with the current leader on the
//! chosen side (with no leader then, the schedule starts at the first tick with one). The old leader receives a
//! command, later each side receives one, and at tick 170 the network heals. Only the majority side can commit;
//! the minority's uncommitted entries are overwritten after healing. Ported from `PartitionScenario`.

use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{RaftBody, RaftCluster, RaftConfig, RaftNote};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, state, Result};
use crate::network::{Mesh, NetworkConditions, TraceEvent};

pub const NAME: &str = "raft-partition";
/// A two-node side is a minority only from five nodes up.
const MINIMUM_NODES: i32 = 5;
pub const PARTITION_AT: SimTime = SimTime::at(80);
const OLD_LEADER_COMMAND_AT: SimTime = SimTime::at(90);
const SIDE_COMMANDS_AT: SimTime = SimTime::at(150);
pub const HEAL_AT: SimTime = SimTime::at(170);
pub const HORIZON: SimTime = SimTime::at(300);

/// Where the leader at the partition ends up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    MinorityLeader,
    MajorityLeader,
}

impl Placement {
    pub fn label(self) -> &'static str {
        match self {
            Placement::MinorityLeader => "minority-leader",
            Placement::MajorityLeader => "majority-leader",
        }
    }

    /// `minority-leader` or `majority-leader`.
    pub fn parse(label: &str) -> Result<Placement> {
        [Placement::MinorityLeader, Placement::MajorityLeader]
            .into_iter()
            .find(|placement| placement.label() == label)
            .map_or_else(
                || {
                    argument(format!(
                        "Expected minority-leader or majority-leader but got {label}"
                    ))
                },
                Ok,
            )
    }
}

/// One command a client handed to a node.
pub struct Sent {
    pub command: String,
    pub target: NodeId,
    pub at: SimTime,
}

impl std::fmt::Display for Sent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}@{}@{}", self.command, self.target, self.at.ticks())
    }
}

/// A finished run: the cluster, its event count, how many ticks the schedule waited for a leader, the old leader,
/// the two-node side, and the commands.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub delay: i64,
    pub old_leader: NodeId,
    pub minority: Vec<NodeId>,
    pub sent: Vec<Sent>,
}

/// The tick a fault schedule starts at, and the scheduler events run to reach it.
pub struct Start {
    pub at: SimTime,
    pub events: u64,
}

impl Start {
    /// How many ticks later than `planned` the schedule starts.
    pub fn delay(&self, planned: SimTime) -> i64 {
        self.at.ticks() as i64 - planned.ticks() as i64
    }
}

/// Runs to `planned`, then tick by tick until some node leads, and returns that tick. Liveness is not guaranteed
/// (ADR-0012), so a run with no leader by `limit` fails.
pub fn run_to_first_leader(
    cluster: &mut RaftCluster,
    planned: SimTime,
    limit: SimTime,
) -> Result<Start> {
    let mut events = cluster.network_mut().run_until(planned, EVENT_BUDGET)?;
    let mut start = planned;
    while cluster.current_leader().is_none() {
        if start >= limit {
            return state(format!(
                "No leader from t={} to t={} to place the partition around",
                planned.ticks(),
                limit.ticks()
            ));
        }
        start = start.plus(1)?;
        events += cluster.network_mut().run_until(start, EVENT_BUDGET)?;
    }
    Ok(Start { at: start, events })
}

/// Runs the phases in time order; each decision uses only the state reached so far. If no node leads at the
/// partition, the whole schedule starts at the first later tick that has a leader, every interval unchanged.
pub fn run(
    placement: Placement,
    nodes: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Run> {
    let mut cluster = raft::cluster(NAME, nodes, MINIMUM_NODES, mesh, config, conditions)?;
    let start = run_to_first_leader(&mut cluster, PARTITION_AT, HORIZON)?;
    let mut events = start.events;
    let delay = start.delay(PARTITION_AT);
    let old_leader = cluster
        .current_leader()
        .expect("the run stopped at a tick with a leader");
    let others: Vec<NodeId> = cluster
        .members()
        .into_iter()
        .filter(|&id| id != old_leader)
        .collect();
    let mut minority = match placement {
        Placement::MinorityLeader => vec![old_leader, others[0]],
        Placement::MajorityLeader => vec![others[0], others[1]],
    };
    minority.sort();
    let majority: Vec<NodeId> = cluster
        .members()
        .into_iter()
        .filter(|id| !minority.contains(id))
        .collect();
    cluster
        .network_mut()
        .schedule_partition(start.at, &minority)?;
    let mut sent = Vec::new();
    let old_leader_command_at = OLD_LEADER_COMMAND_AT.plus(delay)?;
    events += cluster
        .network_mut()
        .run_until(old_leader_command_at, EVENT_BUDGET)?;
    sent.push(send(
        &mut cluster,
        "a=1",
        old_leader,
        old_leader_command_at,
    )?);
    let side_commands_at = SIDE_COMMANDS_AT.plus(delay)?;
    events += cluster
        .network_mut()
        .run_until(side_commands_at, EVENT_BUDGET)?;
    let majority_target = cluster
        .current_leader_among(&majority)?
        .unwrap_or(majority[0]);
    sent.push(send(
        &mut cluster,
        "b=2",
        majority_target,
        side_commands_at,
    )?);
    let minority_follower = *minority
        .iter()
        .find(|&&id| id != old_leader)
        .expect("a two-node side has a node besides the old leader");
    sent.push(send(
        &mut cluster,
        "c=3",
        minority_follower,
        side_commands_at,
    )?);
    cluster.network_mut().schedule_heal(HEAL_AT.plus(delay)?)?;
    events += cluster
        .network_mut()
        .run_until(HORIZON.plus(delay)?, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        delay,
        old_leader,
        minority,
        sent,
    })
}

/// The trace, per-node states, and a partition summary with the invariant result.
pub fn render(
    placement: Placement,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(placement, NODES, mesh, config, conditions)?;
    let scenario = raft::name(&format!("{NAME}-{}", placement.label()), &config, mesh);
    let mut lines = raft::body(&scenario, &run.cluster, run.events)?;
    let outcomes: Vec<String> = run
        .sent
        .iter()
        .map(|sent| {
            let outcome = if applied(&run.cluster, &sent.command) {
                "applied"
            } else {
                "not-applied"
            };
            format!("{}:{outcome}", sent.command)
        })
        .collect();
    let commands: Vec<String> = run.sent.iter().map(Sent::to_string).collect();
    let minority: Vec<String> = run.minority.iter().map(NodeId::to_string).collect();
    lines.push(format!(
        "# partition placement={}{} old-leader={} minority={} commands={} outcome={} leaders={} converged={} {}",
        placement.label(),
        if run.delay > 0 {
            format!(" delay={}", run.delay)
        } else {
            String::new()
        },
        run.old_leader,
        minority.join(","),
        commands.join(","),
        outcomes.join(","),
        raft::leaders(&run.cluster),
        if run.cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(&run.cluster)?
    ));
    Ok(lines)
}

/// True if any node ever applied the command.
pub fn applied(cluster: &RaftCluster, command: &str) -> bool {
    cluster.network().trace().iter().any(|event| {
        matches!(event, TraceEvent::Observed(_, _, RaftNote::Applied { command: applied, .. }) if applied == command)
    })
}

/// Schedules the command as client input to the target at that tick.
pub fn send(cluster: &mut RaftCluster, command: &str, target: NodeId, at: SimTime) -> Result<Sent> {
    cluster.network_mut().schedule_input(
        at,
        target,
        RaftBody::ClientCommand {
            command: command.to_string(),
        },
    )?;
    Ok(Sent {
        command: command.to_string(),
        target,
        at,
    })
}

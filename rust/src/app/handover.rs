//! v1.8 demonstration (ADR-0019) of a leader going down for maintenance. Five servers and a client on the sixth
//! node that writes `x=1`..`x=20` from [`WRITES_FROM`], one every [`WRITE_EVERY`] ticks. At [`MAINTENANCE_AT`] (or
//! the first later tick with a leader) the leader L is to go down: in `transfer` it first hands its leadership to
//! the next server and goes down the tick after it stops leading (or after the transfer aborts); in `crash` it just
//! goes down; in `lost-target` the target crashes at the same moment, so the transfer aborts. L (and a lost target)
//! recovers [`RECOVER_AFTER`] ticks later. The summary counts the ticks without an available leader and the writes
//! that completed. Ported from `HandoverScenario`. v1.22 (ADR-0033) adds `auto`, where L chooses its target, and
//! `down-target` and `down-auto`, where the server after L goes down at the maintenance tick and, [`DOWN_TIMEOUTS`]
//! minimum election timeouts later, the leader of that tick is asked to transfer to it or to a target it chooses.

use super::partition;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    transfers as outcomes, ClientPolicy, Mode, RaftBody, RaftClient, RaftCluster, RaftConfig,
    RaftNote, Role,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, state, Result};
use crate::experiment::{TimeMetric, Timeline};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-handover";
pub const WRITES_FROM: SimTime = SimTime::at(40);
pub const WRITE_EVERY: i64 = 10;
pub const WRITES: i64 = 20;
pub const MAINTENANCE_AT: SimTime = SimTime::at(120);
pub const RECOVER_AFTER: i64 = 80;
pub const RUN_AFTER: i64 = 280;
const TIMEOUT: i64 = 20;
/// ADR-0033: how many minimum election timeouts the server after L has been down when a `down-` variant's leader
/// is asked: past one, the leader no longer counts it as heard from lately.
pub const DOWN_TIMEOUTS: i64 = 2;

/// How the leader goes down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Transfer,
    Crash,
    LostTarget,
    Auto,
    DownTarget,
    DownAuto,
}

impl Variant {
    pub const ALL: [Variant; 6] = [
        Variant::Transfer,
        Variant::Crash,
        Variant::LostTarget,
        Variant::Auto,
        Variant::DownTarget,
        Variant::DownAuto,
    ];

    /// The smallest cluster whose servers left after the maintenance are a majority: three, or five when the
    /// target is lost or down too.
    pub fn minimum_nodes(self) -> i32 {
        if self.target_down() {
            5
        } else {
            3
        }
    }

    /// `transfer`, `crash`, `lost-target`, `auto`, `down-target`, or `down-auto`.
    pub fn label(self) -> &'static str {
        match self {
            Variant::Transfer => "transfer",
            Variant::Crash => "crash",
            Variant::LostTarget => "lost-target",
            Variant::Auto => "auto",
            Variant::DownTarget => "down-target",
            Variant::DownAuto => "down-auto",
        }
    }

    pub fn parse(label: &str) -> Result<Variant> {
        match Variant::ALL.into_iter().find(|variant| variant.label() == label) {
            Some(variant) => Ok(variant),
            None => argument(format!(
                "Expected transfer, crash, lost-target, auto, down-target, or down-auto but got {label}"
            )),
        }
    }

    fn target_down(self) -> bool {
        matches!(
            self,
            Variant::LostTarget | Variant::DownTarget | Variant::DownAuto
        )
    }

    /// True when the leader chooses the target (ADR-0033).
    fn automatic(self) -> bool {
        matches!(self, Variant::Auto | Variant::DownAuto)
    }

    /// True when the leader is asked [`DOWN_TIMEOUTS`] minimum election timeouts after the maintenance tick.
    fn asked_later(self) -> bool {
        matches!(self, Variant::DownTarget | Variant::DownAuto)
    }
}

/// A finished run: the cluster, its event count, how many ticks the schedule waited for a leader, the leader that
/// went down, the transfer target, the client, when the leader was asked to transfer, and when it crashed.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub delay: i64,
    pub leader: NodeId,
    pub target: NodeId,
    pub client: NodeId,
    pub asked_at: SimTime,
    pub crash_at: SimTime,
}

/// Runs the phases in time order; each decision uses only the state reached so far.
pub fn run(
    variant: Variant,
    nodes: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Run> {
    if nodes < variant.minimum_nodes() {
        return argument(format!(
            "{NAME}-{} needs at least {} nodes, not {nodes}",
            variant.label(),
            variant.minimum_nodes()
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
                command: format!("x={}", write + 1),
            },
        )?;
    }
    let start = partition::run_to_first_leader(
        &mut cluster,
        MAINTENANCE_AT,
        MAINTENANCE_AT.plus(RUN_AFTER)?,
    )?;
    let mut events = start.events;
    let mut at = start.at;
    let Some(mut leader) = cluster.current_leader() else {
        return state("No leader at the maintenance");
    };
    let position = servers
        .iter()
        .position(|&server| server == leader)
        .expect("the leader is a server");
    let target = servers[(position + 1) % servers.len()];
    if variant.target_down() {
        cluster.network_mut().schedule_crash(at, target)?;
    }
    if variant.asked_later() {
        // ADR-0033: the leader of the asking tick is asked once the down server's last reply has aged past its
        // window; under loss it may no longer be L.
        let asked = at.plus(DOWN_TIMEOUTS * config.election_timeout_min)?;
        let later = partition::run_to_first_leader(&mut cluster, asked, asked.plus(RUN_AFTER)?)?;
        events += later.events;
        at = later.at;
        let Some(now) = cluster.current_leader() else {
            return state("No leader when the leader is asked");
        };
        leader = now;
    }
    let asked_at = at;
    let mut crash_at = at;
    if variant != Variant::Crash {
        let network = cluster.network_mut();
        let request = if variant.automatic() {
            RaftBody::AutoTransfer
        } else {
            RaftBody::TransferLeadership { target }
        };
        network.schedule_input(at, leader, request)?;
        events += network.run_until(at, EVENT_BUDGET)?;
        while leads(&cluster, leader)? && !aborted(&cluster) && !refused(&cluster) {
            crash_at = crash_at.plus(1)?;
            events += cluster.network_mut().run_until(crash_at, EVENT_BUDGET)?;
        }
        crash_at = crash_at.plus(1)?;
    }
    let network = cluster.network_mut();
    network.schedule_crash(crash_at, leader)?;
    let recover_at = crash_at.plus(RECOVER_AFTER)?;
    network.schedule_recover(recover_at, leader)?;
    if variant.target_down() {
        network.schedule_recover(recover_at, target)?;
    }
    events += network.run_until(crash_at.plus(RUN_AFTER)?, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        delay: start.delay(MAINTENANCE_AT),
        leader,
        target,
        client,
        asked_at,
        crash_at,
    })
}

/// The trace, per-node states, and a summary: the maintenance and crash, every transfer, the ticks without an
/// available leader, the completed writes, and the monitor result.
pub fn render(
    variant: Variant,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(variant, NODES, mesh, config, conditions)?;
    let cluster = &run.cluster;
    let scenario = raft::name(&format!("{NAME}-{}", variant.label()), &config, mesh);
    let mut lines = raft::body(&scenario, cluster, run.events)?;
    let network = cluster.network();
    let timeline = Timeline::of(
        network.trace(),
        &cluster.members(),
        network.now().ticks(),
        cluster.config().election_timeout_min,
    )?;
    let Some(unavailable) = timeline.metric(TimeMetric::UnavailableTicks) else {
        return state("No value present");
    };
    lines.push(format!(
        "# handover variant={}{}{} maintenance={}@{} crash={}@{} transfers={} unavailable={unavailable} writes={}/{WRITES} leaders={} converged={} {}",
        variant.label(),
        if run.delay > 0 {
            format!(" delay={}", run.delay)
        } else {
            String::new()
        },
        if variant.asked_later() {
            format!(
                " down={}@{}",
                run.target,
                MAINTENANCE_AT.plus(run.delay)?.ticks()
            )
        } else {
            String::new()
        },
        run.leader,
        run.asked_at.ticks(),
        run.leader,
        run.crash_at.ticks(),
        transfers(cluster)?,
        completed(cluster),
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

/// Each transfer as `leader->target@startedAt:result[@endedAt]`; `none` without any.
pub fn transfers(cluster: &RaftCluster) -> Result<String> {
    let outcomes = outcomes(cluster.network().trace())?;
    if outcomes.is_empty() {
        return Ok("none".to_string());
    }
    Ok(outcomes
        .iter()
        .map(|outcome| {
            format!(
                "{}->{}@{}:{}{}",
                outcome.leader,
                outcome.target,
                outcome.started_at.ticks(),
                outcome.result.to_string().to_lowercase(),
                outcome
                    .ended_at
                    .map(|end| format!("@{}", end.ticks()))
                    .unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join(","))
}

/// The writes some client observed complete.
pub fn completed(cluster: &RaftCluster) -> usize {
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

fn leads(cluster: &RaftCluster, node: NodeId) -> Result<bool> {
    Ok(cluster.node(node)?.state().role == Role::Leader)
}

/// True once an automatic request was refused (ADR-0033): no transfer started, so there is no abort to wait for.
fn refused(cluster: &RaftCluster) -> bool {
    cluster.network().trace().iter().any(|event| {
        matches!(
            event,
            TraceEvent::Observed(_, _, RaftNote::AutoTransferRejected { .. })
        )
    })
}

fn aborted(cluster: &RaftCluster) -> bool {
    cluster.network().trace().iter().any(|event| {
        matches!(
            event,
            TraceEvent::Observed(_, _, RaftNote::TransferAborted { .. })
        )
    })
}

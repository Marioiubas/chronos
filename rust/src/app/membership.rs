//! v1.10 demonstration (ADR-0021) of membership changes, one server at a time (Ongaro 2014, chapter 4). The servers
//! and a writer client on the node after them, handed a write every [`WRITE_EVERY`] ticks from [`WRITES_FROM`]. At
//! [`REQUEST_AT`] (or the first tick after with a leader) the leader L is asked to change the membership, in one of
//! the [`Variant`]s, and the run ends [`RUN_AFTER`] ticks after the request. The writes keep their ticks whatever
//! happens. Since v1.21 (ADR-0032) three more variants catch a spare up ahead of its addition, or replace every
//! member but L, step by step or in one joint change (§4.3). Ported from `MembershipScenario` (ADR-0041).

use super::handover;
use super::partition;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    ClientPolicy, Membership, MembershipChange, Mode, RaftBody, RaftClient, RaftCluster,
    RaftConfig, RaftNote,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, state, Result};
use crate::experiment::{TimeMetric, Timeline};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::{BTreeMap, BTreeSet};

pub const NAME: &str = "raft-membership";
pub const WRITES_FROM: SimTime = SimTime::at(40);
pub const WRITE_EVERY: i64 = 10;
pub const WRITES: i64 = 30;
pub const REQUEST_AT: SimTime = SimTime::at(60);
pub const RUN_AFTER: i64 = 300;
const TIMEOUT: i64 = 20;
/// The smallest cluster: with fewer servers, a removal leaves a single member.
pub const MINIMUM_NODES: i32 = 3;
/// ADR-0032: how long before its addition [`Variant::AddAhead`] catches the spare up.
pub const AHEAD: i64 = 100;
/// ADR-0032: how long a replacement waits on an unresolved change before handing it again.
pub const STEP_RETRY: i64 = 40;

/// The change L is asked to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// The last server starts as a spare, outside the membership, and L is asked to add it.
    Add,
    /// L is asked to remove the member after it, which keeps running and stops hearing from L.
    Remove,
    /// L is asked to remove itself.
    RemoveLeader,
    /// ADR-0032: like [`Variant::Add`], but L is first asked to catch the spare up ahead, and the leader [`AHEAD`]
    /// ticks later to add it.
    AddAhead,
    /// ADR-0032: the last (n - 1) / 2 servers start as spares; L keeps its place and every other member is replaced
    /// by the spares, one server at a time: each addition, then each removal, handed to the leader of the moment once
    /// the step before has committed. A removed server is shut down once its removal commits (§4.1). A step aborted,
    /// or refused and not resolved, is handed again.
    Replace,
    /// ADR-0032: the same replacement in one joint change (§4.3), handed again in the same way.
    ReplaceJoint,
}

impl Variant {
    pub const ALL: [Variant; 6] = [
        Variant::Add,
        Variant::Remove,
        Variant::RemoveLeader,
        Variant::AddAhead,
        Variant::Replace,
        Variant::ReplaceJoint,
    ];

    /// `add`, `remove`, `remove-leader`, `add-ahead`, `replace`, or `replace-joint`.
    pub fn label(self) -> &'static str {
        match self {
            Variant::Add => "add",
            Variant::Remove => "remove",
            Variant::RemoveLeader => "remove-leader",
            Variant::AddAhead => "add-ahead",
            Variant::Replace => "replace",
            Variant::ReplaceJoint => "replace-joint",
        }
    }

    /// The variant with this label.
    pub fn parse(label: &str) -> Result<Variant> {
        match Variant::ALL.into_iter().find(|variant| variant.label() == label) {
            Some(variant) => Ok(variant),
            None => argument(format!(
                "Expected add, remove, remove-leader, add-ahead, replace, or replace-joint but got {label}"
            )),
        }
    }
}

/// A finished run: the cluster, its event count, the wait for a leader, the leader, its change, and when it was asked;
/// for [`Variant::Replace`], the first step.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub delay: i64,
    pub leader: NodeId,
    pub change: MembershipChange,
    pub at: SimTime,
}

/// Runs the phases in time order; each decision uses only the state reached so far.
pub fn run(
    variant: Variant,
    nodes: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Run> {
    if nodes < MINIMUM_NODES {
        return argument(format!(
            "{NAME}-{} needs at least {MINIMUM_NODES} nodes, not {nodes}",
            variant.label()
        ));
    }
    let servers: Vec<NodeId> = (1..=nodes as u32).map(NodeId::of).collect();
    let spares: Vec<NodeId> = match variant {
        Variant::Add | Variant::AddAhead => vec![*servers.last().expect("at least three servers")],
        Variant::Replace | Variant::ReplaceJoint => {
            servers[(nodes - (nodes - 1) / 2) as usize..].to_vec()
        }
        Variant::Remove | Variant::RemoveLeader => Vec::new(),
    };
    let members: Vec<NodeId> = servers
        .iter()
        .copied()
        .filter(|server| !spares.contains(server))
        .collect();
    let client = NodeId::of(nodes as u32 + 1);
    let policy = ClientPolicy::of(Mode::ExactlyOnce, WRITES_FROM.ticks() as i64, TIMEOUT)?;
    let mut clients = BTreeMap::new();
    clients.insert(client, RaftClient::new(&servers, &[], policy)?);
    let mut cluster = RaftCluster::with_spares(
        raft::topology(mesh, nodes, 1)?,
        config,
        conditions,
        clients,
        &spares,
    )?;
    for write in 0..WRITES {
        cluster.network_mut().schedule_input(
            WRITES_FROM.plus(write * WRITE_EVERY)?,
            client,
            RaftBody::ClientCommand {
                command: format!("x={}", write + 1),
            },
        )?;
    }
    let start =
        partition::run_to_first_leader(&mut cluster, REQUEST_AT, REQUEST_AT.plus(RUN_AFTER)?)?;
    let Some(leader) = cluster.current_leader() else {
        return state("No value present");
    };
    let mut target: BTreeSet<NodeId> = spares.iter().copied().collect();
    target.insert(leader);
    let target = Membership::of(target);
    let change = match variant {
        Variant::Add | Variant::AddAhead | Variant::Replace => {
            MembershipChange::AddServer(spares[0])
        }
        Variant::Remove => {
            let position = members
                .iter()
                .position(|&member| member == leader)
                .expect("the first leader is a member");
            MembershipChange::RemoveServer(members[(position + 1) % members.len()])
        }
        Variant::RemoveLeader => MembershipChange::RemoveServer(leader),
        Variant::ReplaceJoint => MembershipChange::joint(target.clone())?,
    };
    let mut events = start.events;
    let delay = start.delay(REQUEST_AT);
    if variant == Variant::AddAhead {
        cluster.network_mut().schedule_input(
            start.at,
            leader,
            RaftBody::CatchUp { server: spares[0] },
        )?;
        let added = partition::run_to_first_leader(
            &mut cluster,
            start.at.plus(AHEAD)?,
            start.at.plus(AHEAD + RUN_AFTER)?,
        )?;
        events += added.events;
        let Some(adder) = cluster.current_leader() else {
            return state("No value present");
        };
        let network = cluster.network_mut();
        network.schedule_input(added.at, adder, RaftBody::Change(change.clone()))?;
        events += network.run_until(added.at.plus(RUN_AFTER)?, EVENT_BUDGET)?;
        return Ok(Run {
            cluster,
            events,
            delay,
            leader,
            change,
            at: added.at,
        });
    }
    if variant == Variant::Replace || variant == Variant::ReplaceJoint {
        events += replace(
            &mut cluster,
            variant == Variant::Replace,
            &members,
            &target,
            start.at,
            start.at.plus(RUN_AFTER)?,
        )?;
        return Ok(Run {
            cluster,
            events,
            delay,
            leader,
            change,
            at: start.at,
        });
    }
    let network = cluster.network_mut();
    network.schedule_input(start.at, leader, RaftBody::Change(change.clone()))?;
    events += network.run_until(start.at.plus(RUN_AFTER)?, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        delay,
        leader,
        change,
        at: start.at,
    })
}

/// ADR-0032: runs tick by tick from `from` to `end`, handing the leader of the moment the next change towards `target`:
/// with `stepwise`, a single-server step (additions first, in node order, then removals), else one joint change to
/// `target`. A change is handed again once it is resolved: the committed membership changed to a simple one, the
/// change was aborted, or [`STEP_RETRY`] ticks passed (after a refusal, or with no answer). A member of `old` outside
/// the committed membership is shut down the next tick (§4.1).
fn replace(
    cluster: &mut RaftCluster,
    stepwise: bool,
    old: &[NodeId],
    target: &Membership,
    from: SimTime,
    end: SimTime,
) -> Result<u64> {
    let mut events = 0;
    let mut handed: Option<(SimTime, Membership)> = None;
    let mut traced = cluster.network().trace().len();
    let mut now = from;
    while now < end {
        if now > from {
            events += cluster.network_mut().run_until(now, EVENT_BUDGET)?;
        }
        let committed = cluster.committed_membership();
        for &server in old {
            if !committed.contains(server) && !cluster.network().is_crashed(server) {
                cluster.network_mut().schedule_crash(now.plus(1)?, server)?;
            }
        }
        let trace = cluster.network().trace();
        let aborted = trace[traced..].iter().any(|event| {
            matches!(
                event,
                TraceEvent::Observed(_, _, RaftNote::MembershipChangeAborted { .. })
            )
        });
        traced = trace.len();
        if committed != *target {
            let resolved = match &handed {
                None => true,
                Some((at, from_membership)) => {
                    aborted
                        || (committed != *from_membership && !committed.is_joint())
                        || now.ticks() - at.ticks() >= STEP_RETRY as u64
                }
            };
            if let (true, Some(leader)) = (resolved, cluster.current_leader()) {
                let change = if stepwise {
                    step(&committed, target)?
                } else {
                    MembershipChange::joint(target.clone())?
                };
                handed = Some((now, committed));
                cluster
                    .network_mut()
                    .schedule_input(now, leader, RaftBody::Change(change))?;
            }
        }
        now = now.plus(1)?;
    }
    Ok(events + cluster.network_mut().run_until(end, EVENT_BUDGET)?)
}

/// The next single-server step from `committed` to `target`: an addition first, else a removal.
fn step(committed: &Membership, target: &Membership) -> Result<MembershipChange> {
    if let Some(missing) = target
        .members()
        .into_iter()
        .find(|server| !committed.contains(*server))
    {
        return Ok(MembershipChange::AddServer(missing));
    }
    match committed
        .members()
        .into_iter()
        .find(|server| !target.contains(*server))
    {
        Some(extra) => Ok(MembershipChange::RemoveServer(extra)),
        None => state("No value present"),
    }
}

/// The trace, per-node states, and a summary: the request, how the change went, its cost, and the monitor result.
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
    let bootstrap = cluster.bootstrap();
    let bootstraps: BTreeMap<NodeId, Membership> = cluster
        .members()
        .into_iter()
        .map(|id| {
            let own = if bootstrap.contains(id) {
                bootstrap.clone()
            } else {
                Membership::EMPTY
            };
            (id, own)
        })
        .collect();
    let timeline = Timeline::of_bootstraps(
        network.trace(),
        bootstraps,
        network.now().ticks(),
        cluster.config().election_timeout_min,
    )?;
    let Some(unavailable) = timeline.metric(TimeMetric::UnavailableTicks) else {
        return state("No value present");
    };
    lines.push(format!(
        "# membership variant={}{} request={}@{}{} changes={}{} membership={} unavailable={unavailable} \
         final-term={} writes={}/{WRITES} leaders={} converged={} {}",
        variant.label(),
        if run.delay > 0 {
            format!(" delay={}", run.delay)
        } else {
            String::new()
        },
        label(&run.change),
        run.at.ticks(),
        if variant == Variant::AddAhead {
            format!(" ahead={}", ahead(cluster))
        } else {
            String::new()
        },
        changes(cluster)?,
        if variant == Variant::Replace || variant == Variant::ReplaceJoint {
            format!(" stopped={}", stopped(cluster))
        } else {
            String::new()
        },
        cluster.committed_membership(),
        final_term(cluster),
        handover::completed(cluster),
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

/// ADR-0032: each catch-up ahead, `leader:server@tick`; `none` without one.
pub fn ahead(cluster: &RaftCluster) -> String {
    let started: Vec<String> = cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(time, node, RaftNote::CatchUpStarted { server, .. }) => {
                Some(format!("{node}:{server}@{}", time.ticks()))
            }
            _ => None,
        })
        .collect();
    if started.is_empty() {
        "none".to_string()
    } else {
        started.join(",")
    }
}

/// ADR-0032: each server shut down, `server@tick`; `none` without one.
pub fn stopped(cluster: &RaftCluster) -> String {
    let stopped: Vec<String> = cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Crashed(time, node) => Some(format!("{node}@{}", time.ticks())),
            _ => None,
        })
        .collect();
    if stopped.is_empty() {
        "none".to_string()
    } else {
        stopped.join(",")
    }
}

/// `add-n4`, `remove-n2`, or `joint-n1+n4+n5` (ADR-0032).
pub fn label(change: &MembershipChange) -> String {
    match change {
        MembershipChange::AddServer(server) => format!("add-{server}"),
        MembershipChange::RemoveServer(server) => format!("remove-{server}"),
        MembershipChange::JointChange(target) => format!(
            "joint-{}",
            target
                .members()
                .iter()
                .map(NodeId::to_string)
                .collect::<Vec<_>>()
                .join("+")
        ),
    }
}

/// Each change in trace order: `leader:change@start` and how it ended, `:committed@tick`, `:aborted-reason@tick`, or
/// nothing while open; a refused request as `node:change:rejected-reason@tick`; `none` without either.
pub fn changes(cluster: &RaftCluster) -> Result<String> {
    let mut changes: Vec<String> = Vec::new();
    // The position in changes of each term's open change; a term has one leader making one change at a time.
    let mut open: BTreeMap<i64, usize> = BTreeMap::new();
    let close = |open: &mut BTreeMap<i64, usize>, term: i64| match open.remove(&term) {
        Some(position) => Ok(position),
        None => state(format!("No open change of term {term}")),
    };
    for event in cluster.network().trace() {
        let TraceEvent::Observed(time, node, note) = event else {
            continue;
        };
        let tick = time.ticks();
        match note {
            RaftNote::MembershipChangeStarted { term, change } => {
                open.insert(*term, changes.len());
                changes.push(format!("{node}:{}@{tick}", label(change)));
            }
            RaftNote::MembershipChangeCommitted { term, .. } => {
                let position = close(&mut open, *term)?;
                changes[position] += &format!(":committed@{tick}");
            }
            RaftNote::MembershipChangeAborted { term, reason, .. } => {
                let position = close(&mut open, *term)?;
                changes[position] +=
                    &format!(":aborted-{}@{tick}", reason_text(&reason.to_string()));
            }
            RaftNote::MembershipChangeRejected { change, reason } => changes.push(format!(
                "{node}:{}:rejected-{}@{tick}",
                label(change),
                reason_text(&reason.to_string())
            )),
            _ => {}
        }
    }
    Ok(if changes.is_empty() {
        "none".to_string()
    } else {
        changes.join(",")
    })
}

fn reason_text(name: &str) -> String {
    name.to_lowercase().replace('_', "-")
}

/// The highest term any server was observed in (Java's `FINAL_TERM` metric).
pub fn final_term(cluster: &RaftCluster) -> i64 {
    cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(_, _, RaftNote::State(observed)) => Some(observed.term),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

//! Time-series metrics (ADR-0014, ADR-0025, ADR-0031), ported from Java's `Timeline`: a run's trace replayed tick
//! by tick into per-tick series and whole-run metrics. A node's membership starts as its bootstrap membership and
//! follows its membership adoptions (ADR-0021). Two available leaders at once fail loudly, unless a server had lost
//! writes in a crash before that tick (ADR-0038): then neither is available, and election safety is the monitor's.

use crate::consensus::{server_made, Membership, Raft, RaftBody, RaftNote, Role, KEEPALIVE};
use crate::core::NodeId;
use crate::error::{argument, state, Result};
use crate::network::TraceEvent;
use std::collections::{BTreeMap, BTreeSet};

/// A per-tick series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Series {
    /// 1 while a leader can serve the whole cluster, else 0.
    Available,
    /// The servers that are up and believe they lead.
    Leaders,
    /// The highest term any server has reached.
    Term,
    /// The applied indexes' spread among servers that are up.
    AppliedSpread,
    /// 1 while the available leader heard from a majority within the window (ADR-0025).
    Confirmed,
    /// 1 while the available leader committed a client command within the window (ADR-0031).
    Committing,
}

impl Series {
    pub const ALL: [Series; 6] = [
        Series::Available,
        Series::Leaders,
        Series::Term,
        Series::AppliedSpread,
        Series::Confirmed,
        Series::Committing,
    ];

    /// The CSV column and plan name, for example `applied_spread`.
    pub fn column(self) -> &'static str {
        match self {
            Series::Available => "available",
            Series::Leaders => "leaders",
            Series::Term => "term",
            Series::AppliedSpread => "applied_spread",
            Series::Confirmed => "confirmed",
            Series::Committing => "committing",
        }
    }

    /// The series with this column name.
    pub fn parse(column: &str) -> Result<Series> {
        match Series::ALL
            .into_iter()
            .find(|series| series.column() == column)
        {
            Some(series) => Ok(series),
            None => argument(format!("Unknown series {column}")),
        }
    }
}

/// A whole-run metric; empty where the run never reached what it counts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TimeMetric {
    /// Ticks without an available leader after the first one.
    UnavailableTicks,
    /// Ticks with more servers believing they lead than available leaders.
    StaleTicks,
    /// The tick the last available leadership began, if one held at the end.
    SettledTick,
    /// Ticks without a confirmed leader after the first one.
    UnconfirmedTicks,
    /// Ticks without a committing leader after the first one.
    StalledTicks,
    /// The longest run of such ticks.
    LongestStall,
}

impl TimeMetric {
    pub const ALL: [TimeMetric; 6] = [
        TimeMetric::UnavailableTicks,
        TimeMetric::StaleTicks,
        TimeMetric::SettledTick,
        TimeMetric::UnconfirmedTicks,
        TimeMetric::StalledTicks,
        TimeMetric::LongestStall,
    ];

    /// The CSV column, for example `settled_tick`.
    pub fn column(self) -> &'static str {
        match self {
            TimeMetric::UnavailableTicks => "unavailable_ticks",
            TimeMetric::StaleTicks => "stale_ticks",
            TimeMetric::SettledTick => "settled_tick",
            TimeMetric::UnconfirmedTicks => "unconfirmed_ticks",
            TimeMetric::StalledTicks => "stalled_ticks",
            TimeMetric::LongestStall => "longest_stall",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Leadership {
    node: NodeId,
    term: i64,
}

struct NodeState {
    term: i64,
    role: Role,
    up: bool,
    applied: i64,
    membership: Membership,
    /// When this server, leading, last heard an answer of its term from each server.
    heard: BTreeMap<NodeId, i64>,
    /// The last tick it applied a client command of its term; -1 for none.
    committed: i64,
}

impl NodeState {
    fn new(membership: Membership) -> NodeState {
        NodeState {
            term: 0,
            role: Role::Follower,
            up: true,
            applied: 0,
            membership,
            heard: BTreeMap::new(),
            committed: -1,
        }
    }
}

/// A replayed run.
pub struct Timeline {
    end: u64,
    samples: BTreeMap<Series, Vec<i64>>,
    metrics: BTreeMap<TimeMetric, Option<i64>>,
}

impl Timeline {
    /// The timeline of a trace whose every member starts in one membership of `members`, up to `end`, judging
    /// confirmation and commits within `window` ticks.
    pub fn of(
        trace: &[TraceEvent<Raft>],
        members: &[NodeId],
        end: u64,
        window: i64,
    ) -> Result<Timeline> {
        if members.is_empty() {
            return argument("A timeline needs members and a non-negative end tick");
        }
        let all = Membership::of(members.iter().copied());
        let bootstraps = members.iter().map(|&id| (id, all.clone())).collect();
        Timeline::of_bootstraps(trace, bootstraps, end, window)
    }

    /// The timeline of a trace whose servers start in `bootstraps` (ADR-0021).
    pub fn of_bootstraps(
        trace: &[TraceEvent<Raft>],
        bootstraps: BTreeMap<NodeId, Membership>,
        end: u64,
        window: i64,
    ) -> Result<Timeline> {
        if bootstraps.is_empty() {
            return argument("A timeline needs members and a non-negative end tick");
        }
        if window < 1 {
            return argument(format!("A window of at least one tick, not {window}"));
        }
        let mut timeline = Timeline {
            end,
            samples: BTreeMap::new(),
            metrics: BTreeMap::new(),
        };
        timeline.replay(trace, bootstraps, window)?;
        Ok(timeline)
    }

    pub fn end(&self) -> u64 {
        self.end
    }

    pub fn value(&self, series: Series, tick: u64) -> Result<i64> {
        if tick > self.end {
            return argument(format!("Tick {tick} is outside 0..{}", self.end));
        }
        Ok(self.samples[&series][tick as usize])
    }

    pub fn metric(&self, metric: TimeMetric) -> Option<i64> {
        self.metrics[&metric]
    }

    fn replay(
        &mut self,
        trace: &[TraceEvent<Raft>],
        bootstraps: BTreeMap<NodeId, Membership>,
        window: i64,
    ) -> Result<()> {
        let mut nodes: BTreeMap<NodeId, NodeState> = bootstraps
            .into_iter()
            .map(|(id, membership)| (id, NodeState::new(membership)))
            .collect();
        let length = self.end as usize + 1;
        for series in Series::ALL {
            self.samples.insert(series, vec![0; length]);
        }
        let mut side: Option<BTreeSet<NodeId>> = None;
        let mut highest_term = 0;
        let mut previous_time = 0;
        let mut current: Option<Leadership> = None;
        let mut current_since = 0;
        let mut first_available = -1;
        let mut unavailable = 0;
        let mut first_confirmed = -1;
        let mut unconfirmed = 0;
        let mut first_committing = -1;
        let mut stalled = 0;
        let mut stall = 0;
        let mut longest_stall = 0;
        let mut stale = 0;
        // ADR-0038: whether a server has lost writes in a crash so far.
        let mut lost_writes = false;
        let mut next = 0;
        for tick in 0..=self.end {
            let now = tick as i64;
            while next < trace.len() && trace[next].time().ticks() <= tick {
                let event = &trace[next];
                next += 1;
                if event.time().ticks() < previous_time {
                    return argument(format!(
                        "The trace is not in time order at t={}",
                        event.time().ticks()
                    ));
                }
                previous_time = event.time().ticks();
                match event {
                    TraceEvent::Observed(_, node, RaftNote::State(observed)) => {
                        let known = known(&mut nodes, *node)?;
                        if observed.term != known.term {
                            known.heard.clear();
                            known.committed = -1;
                        }
                        known.term = observed.term;
                        known.role = observed.role;
                        highest_term = highest_term.max(observed.term);
                    }
                    TraceEvent::Observed(
                        _,
                        node,
                        RaftNote::Applied {
                            index,
                            term,
                            command,
                            ..
                        },
                    ) => {
                        let known = known(&mut nodes, *node)?;
                        known.applied = *index;
                        if !server_made(command) && command != KEEPALIVE && *term == known.term {
                            known.committed = now;
                        }
                    }
                    TraceEvent::Observed(
                        _,
                        node,
                        RaftNote::SnapshotInstalled { index, .. }
                        | RaftNote::SnapshotRestored { index, .. },
                    ) => known(&mut nodes, *node)?.applied = *index,
                    TraceEvent::Observed(
                        _,
                        node,
                        RaftNote::MembershipAdopted { membership, .. },
                    ) => {
                        known(&mut nodes, *node)?.membership = membership.clone();
                    }
                    TraceEvent::Observed(_, _, RaftNote::DiskRestored { lost, .. }) => {
                        lost_writes |= *lost > 0;
                    }
                    TraceEvent::Crashed(_, node) => {
                        let known = known(&mut nodes, *node)?;
                        known.up = false;
                        known.heard.clear();
                        known.committed = -1;
                    }
                    TraceEvent::Delivered(_, message) => {
                        if let Some(receiver) = nodes.get_mut(&message.destination()) {
                            let term = match message.body() {
                                RaftBody::AppendReply { term, .. } => *term,
                                RaftBody::VoteReply {
                                    term,
                                    granted: true,
                                } => *term,
                                _ => -1,
                            };
                            if term == receiver.term {
                                receiver.heard.insert(message.source(), now);
                            }
                        }
                    }
                    TraceEvent::Recovered(_, node) => {
                        let known = known(&mut nodes, *node)?;
                        known.up = true;
                        known.applied = 0;
                    }
                    TraceEvent::Partitioned(_, partitioned, _) => {
                        side = Some(partitioned.iter().copied().collect());
                    }
                    TraceEvent::Healed(_) => side = None,
                    _ => {}
                }
            }
            let available = available(&nodes, side.as_ref(), tick, lost_writes)?;
            let leaders = nodes
                .values()
                .filter(|known| known.up && known.role == Role::Leader)
                .count() as i64;
            let index = tick as usize;
            self.set(Series::Available, index, available.is_some() as i64);
            self.set(Series::Leaders, index, leaders);
            self.set(Series::Term, index, highest_term);
            self.set(Series::AppliedSpread, index, spread(&nodes));
            let confirmed =
                available.is_some_and(|leader| confirmed(&nodes, leader.node, now, window));
            self.set(Series::Confirmed, index, confirmed as i64);
            if confirmed && first_confirmed < 0 {
                first_confirmed = now;
            }
            if !confirmed && first_confirmed >= 0 {
                unconfirmed += 1;
            }
            let committing = available.is_some_and(|leader| {
                let committed = nodes[&leader.node].committed;
                committed >= 0 && committed > now - window
            });
            self.set(Series::Committing, index, committing as i64);
            if committing && first_committing < 0 {
                first_committing = now;
            }
            if !committing && first_committing >= 0 {
                stalled += 1;
                stall += 1;
                longest_stall = longest_stall.max(stall);
            } else {
                stall = 0;
            }
            if available != current {
                current = available;
                current_since = now;
            }
            if available.is_some() && first_available < 0 {
                first_available = now;
            }
            if available.is_none() && first_available >= 0 {
                unavailable += 1;
            }
            if leaders > available.is_some() as i64 {
                stale += 1;
            }
        }
        if next < trace.len() {
            return argument(format!(
                "The trace continues after the end tick {}",
                self.end
            ));
        }
        let from = |first: i64, value: i64| (first >= 0).then_some(value);
        self.metrics.insert(
            TimeMetric::UnavailableTicks,
            from(first_available, unavailable),
        );
        self.metrics.insert(TimeMetric::StaleTicks, Some(stale));
        self.metrics
            .insert(TimeMetric::SettledTick, current.map(|_| current_since));
        self.metrics.insert(
            TimeMetric::UnconfirmedTicks,
            from(first_confirmed, unconfirmed),
        );
        self.metrics
            .insert(TimeMetric::StalledTicks, from(first_committing, stalled));
        self.metrics.insert(
            TimeMetric::LongestStall,
            from(first_committing, longest_stall),
        );
        Ok(())
    }

    fn set(&mut self, series: Series, index: usize, value: i64) {
        self.samples
            .get_mut(&series)
            .expect("every series is sampled")[index] = value;
    }
}

fn known(nodes: &mut BTreeMap<NodeId, NodeState>, node: NodeId) -> Result<&mut NodeState> {
    match nodes.get_mut(&node) {
        Some(known) => Ok(known),
        None => argument(format!("The trace names {node}, which is not a member")),
    }
}

/// Whether the leader heard from a majority of its membership, itself included, within the window.
fn confirmed(nodes: &BTreeMap<NodeId, NodeState>, leader: NodeId, tick: i64, window: i64) -> bool {
    let known = &nodes[&leader];
    let mut heard = BTreeSet::from([leader]);
    heard.extend(
        known
            .heard
            .iter()
            .filter(|(_, &at)| at > tick - window)
            .map(|(&server, _)| server),
    );
    known.membership.is_majority(&heard)
}

/// The leader that is up, reaches a majority of its membership on its side of any partition, and holds a term at
/// least as high as theirs; none without one. Two such leaders fail: the disk faults that could explain them come
/// later (ADR-0038).
fn available(
    nodes: &BTreeMap<NodeId, NodeState>,
    side: Option<&BTreeSet<NodeId>>,
    tick: u64,
    lost_writes: bool,
) -> Result<Option<Leadership>> {
    let mut found = Vec::new();
    for (&id, leader) in nodes {
        if !leader.up || leader.role != Role::Leader {
            continue;
        }
        let on_side = side.is_some_and(|side| side.contains(&id));
        let mut reachable = BTreeSet::new();
        let mut highest = 0;
        for (&other, known) in nodes {
            let same_side = side.is_none_or(|side| side.contains(&other) == on_side);
            if known.up && same_side && leader.membership.contains(other) {
                reachable.insert(other);
                highest = highest.max(known.term);
            }
        }
        if leader.membership.is_majority(&reachable) && leader.term >= highest {
            found.push(Leadership {
                node: id,
                term: leader.term,
            });
        }
    }
    if found.len() > 1 && lost_writes {
        // ADR-0038: a split after lost writes; neither leader serves the whole cluster.
        return Ok(None);
    }
    if found.len() > 1 {
        let listed: Vec<String> = found
            .iter()
            .map(|leader| format!("Leadership[node={}, term={}]", leader.node, leader.term))
            .collect();
        return state(format!(
            "Two available leaders at t={tick}: [{}]",
            listed.join(", ")
        ));
    }
    Ok(found.first().copied())
}

/// The highest applied index minus the lowest among servers that are up; 0 with none up.
fn spread(nodes: &BTreeMap<NodeId, NodeState>) -> i64 {
    let applied: Vec<i64> = nodes
        .values()
        .filter(|known| known.up)
        .map(|known| known.applied)
        .collect();
    match (applied.iter().min(), applied.iter().max()) {
        (Some(low), Some(high)) => high - low,
        _ => 0,
    }
}

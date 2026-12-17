//! v1.13 demonstration (ADR-0024) of lease-based reads and a clock that drifts (Ongaro 2014, §6.4.1): servers with a
//! lease bound, a writer and a reader numbered after them, both exactly-once with a retry timeout of 20 ticks. Every
//! fault and input happens at a fixed tick:
//!
//! - the writer is handed `x=1` at t=50, `x=2` at t=90, and `x=3` at t=150;
//! - the reader is handed `?x` at t=55, every ten ticks from t=85 to t=195, and at t=215 and t=235;
//! - at [`CUT_AT`] the server leading then (n1 if none leads) is cut off with the reader, and its clock runs at the
//!   demo's rate from then on; the cut heals at [`HEAL_AT`].
//!
//! Only the fault's target depends on the run. The run ends at [`HORIZON`]. A configuration without a vote rule gets
//! the vote lease, and one without a lease bound gets [`BOUND`]. Since ADR-0029 the fault may instead change every
//! other server's clock (`clock=followers`), and it scales the clock it finds: each named clock runs RATE/1000 times
//! as fast as before. Ported from `DriftScenario`.

use super::client;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    ClientPolicy, Mode, RaftBody, RaftClient, RaftCluster, RaftConfig, ReadMode, Reads,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::{Mesh, NetworkConditions};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-drift";
/// The assumed drift bound unless a configuration names one: no clock 1.1 times as fast as another.
pub const BOUND: i32 = 1100;
/// The leader's clock rates experiments run, per thousand (ADR-0024).
pub const RATES: [i32; 5] = [1000, 950, 500, 250, 100];
/// The read modes experiments run.
pub const MODES: [ReadMode; 2] = [ReadMode::ReadIndex, ReadMode::Lease];
/// The followers' clock rates experiments run, per thousand (ADR-0029).
pub const FOLLOWER_RATES: [i32; 3] = [1100, 2000, 4000];
pub const CUT_AT: SimTime = SimTime::at(80);
pub const HEAL_AT: SimTime = SimTime::at(200);
pub const HORIZON: SimTime = SimTime::at(300);
const TIMEOUT: i64 = 20;
const START: i64 = 40;
const MINIMUM_NODES: i32 = 3;
const WRITES_AT: [u64; 3] = [50, 90, 150];

/// Whose clock the fault at the cut changes (ADR-0029): the server cut off, or every other server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    Leader,
    Followers,
}

impl Clock {
    pub fn label(self) -> &'static str {
        match self {
            Clock::Leader => "leader",
            Clock::Followers => "followers",
        }
    }

    /// The clock named `label`, `leader` or `followers`; fails for any other text.
    pub fn parse(label: &str) -> Result<Clock> {
        match label {
            "leader" => Ok(Clock::Leader),
            "followers" => Ok(Clock::Followers),
            _ => argument(format!(
                "Expected clock=leader or clock=followers, not {label}"
            )),
        }
    }
}

/// When the reader is handed `?x`: t=55, every ten ticks from t=85 to t=195, then t=215 and t=235.
fn reads_at() -> Vec<u64> {
    let mut ticks = vec![55];
    ticks.extend((85..=195).step_by(10));
    ticks.extend([215, 235]);
    ticks
}

/// A finished run: the cluster, its event count, the server cut off, the writer, and the reader.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub cut_off: NodeId,
    pub writer: NodeId,
    pub reader: NodeId,
}

/// `config` with the vote lease if it has no vote rule, and [`BOUND`] if it has no lease bound.
pub fn leasing(config: RaftConfig) -> Result<RaftConfig> {
    let mut used = config;
    if !used.vote_lease && !used.pre_vote {
        used.vote_lease = true;
        used = used.checked()?;
    }
    if used.lease_bound == 0 {
        used.lease_bound = BOUND;
        used = used.checked()?;
    }
    Ok(used)
}

/// Fails unless `rate` / 1000 of every clock rate the drift can draw, up to `1000 + max_drift`, stays within 1 to
/// 4000 per thousand (ADR-0029): the fault scales the rate it finds.
pub fn require_rate(rate: i32, max_drift: i32) -> Result<()> {
    let fastest = i64::from(rate) * (1000 + i64::from(max_drift)) / 1000;
    if rate < 1 || fastest > 4000 {
        return argument(format!(
            "A rate of {rate} under drift {max_drift} could run a clock at {fastest} per thousand, beyond 1 to 4000"
        ));
    }
    Ok(())
}

/// Runs with [`leasing`] of `config`. At the cut each clock `clock` names runs `rate` / 1000 times as fast as
/// before, rounded down and at least 1.
pub fn run(
    reads: ReadMode,
    clock: Clock,
    rate: i32,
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
    if reads != ReadMode::ReadIndex && reads != ReadMode::Lease {
        return argument(format!(
            "{NAME} reads by ReadIndex or under a lease, not {}",
            reads.label()
        ));
    }
    require_rate(rate, conditions.max_drift_per_mille())?;
    let servers: Vec<NodeId> = (1..=nodes as u32).map(NodeId::of).collect();
    let writer = NodeId::of(nodes as u32 + 1);
    let reader = NodeId::of(nodes as u32 + 2);
    let mut clients = BTreeMap::new();
    clients.insert(
        writer,
        RaftClient::new(
            &servers,
            &[],
            ClientPolicy::of(Mode::ExactlyOnce, START, TIMEOUT)?,
        )?,
    );
    clients.insert(
        reader,
        RaftClient::new(
            &servers,
            &[],
            ClientPolicy::of(Mode::ExactlyOnce, START, TIMEOUT)?.with_reads(reads)?,
        )?,
    );
    let mut cluster = RaftCluster::with_clients(
        raft::topology(mesh, nodes, 2)?,
        leasing(config)?,
        conditions,
        clients,
    )?;
    let network = cluster.network_mut();
    for (i, at) in WRITES_AT.iter().enumerate() {
        network.schedule_input(
            SimTime::at(*at),
            writer,
            RaftBody::ClientCommand {
                command: format!("x={}", i + 1),
            },
        )?;
    }
    for at in reads_at() {
        network.schedule_input(
            SimTime::at(at),
            reader,
            RaftBody::ClientCommand {
                command: "?x".into(),
            },
        )?;
    }
    let mut events = network.run_until(SimTime::at(CUT_AT.ticks() - 1), EVENT_BUDGET)?;
    let cut_off = cluster.current_leader().unwrap_or(servers[0]);
    let network = cluster.network_mut();
    network.schedule_partition(CUT_AT, &[cut_off, reader])?;
    // ADR-0029: the fault scales each clock it names, read at t=79; a rate equal to the current one is no fault.
    for server in &servers {
        if (*server == cut_off) == (clock == Clock::Leader) {
            let scaled = u64::from(network.clock_rate(*server)?) * rate as u64 / 1000;
            network.schedule_clock_rate(CUT_AT, *server, scaled.max(1) as u32)?;
        }
    }
    network.schedule_heal(HEAL_AT)?;
    events += network.run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        cut_off,
        writer,
        reader,
    })
}

/// The trace, per-node states, and a summary: whom the cut took, the reads answered under a lease, by ReadIndex,
/// and stale, and the writes. The scenario name and the summary say `followers` only when those clocks changed.
pub fn render(
    reads: ReadMode,
    clock: Clock,
    rate: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(reads, clock, rate, NODES, mesh, config, conditions)?;
    let cluster = &run.cluster;
    let used = leasing(config)?;
    let variant = if clock == Clock::Followers {
        "-followers"
    } else {
        ""
    };
    let scenario = raft::name(
        &format!("{NAME}-{}{variant}-{rate}", reads.label()),
        &used,
        mesh,
    );
    let mut lines = raft::body(&scenario, cluster, run.events)?;
    let outcomes = Reads::of(cluster.network().trace());
    let under_lease = outcomes.iter().filter(|read| read.read.lease).count();
    let fallbacks = outcomes
        .iter()
        .filter(|read| read.read.mode == ReadMode::Lease && !read.read.lease)
        .count();
    let stale = outcomes.iter().filter(|read| read.stale()).count();
    let writes: Vec<String> = (1..=WRITES_AT.len())
        .map(|i| {
            let command = format!("x={i}");
            format!("{command}:{}", client::outcome(cluster, &command))
        })
        .collect();
    lines.push(format!(
        "# drift reads={}{} rate={rate} bound={} lease={} cut={} reads={} under-lease={under_lease} \
         fallbacks={fallbacks} stale={stale} writes={} leaders={} converged={} {}",
        reads.label(),
        if clock == Clock::Followers {
            " clock=followers"
        } else {
            ""
        },
        used.lease_bound,
        used.lease_ticks(),
        run.cut_off,
        outcomes.len(),
        writes.join(","),
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_at(reads: ReadMode, clock: Clock, rate: i32) -> Run {
        run(
            reads,
            clock,
            rate,
            NODES,
            &Mesh::uniform(raft::LATENCY).unwrap(),
            raft::config(),
            NetworkConditions::FIXED,
        )
        .unwrap()
    }

    #[test]
    fn leasing_adds_the_vote_lease_and_the_bound_only_when_missing() {
        let used = leasing(raft::config()).unwrap();
        assert!(used.vote_lease);
        assert_eq!(BOUND, used.lease_bound);
        assert_eq!(18, used.lease_ticks());
        let mut pre_vote = raft::config();
        pre_vote.pre_vote = true;
        pre_vote.lease_bound = 1500;
        let used = leasing(pre_vote).unwrap();
        assert!(!used.vote_lease);
        assert_eq!(1500, used.lease_bound);
    }

    #[test]
    fn a_rate_is_checked_against_the_drift() {
        assert!(require_rate(4000, 0).is_ok());
        assert!(require_rate(3000, 300).is_ok());
        assert_eq!(
            "A rate of 4000 under drift 300 could run a clock at 5200 per thousand, beyond 1 to 4000",
            require_rate(4000, 300).unwrap_err().to_string()
        );
        assert!(require_rate(0, 0).is_err());
        assert_eq!(
            "Expected clock=leader or clock=followers, not all",
            Clock::parse("all").unwrap_err().to_string()
        );
    }

    #[test]
    fn with_exact_clocks_every_lease_read_is_answered_under_the_lease_and_none_is_stale() {
        let run = run_at(ReadMode::Lease, Clock::Leader, 1000);
        let outcomes = Reads::of(run.cluster.network().trace());
        assert_eq!(15, outcomes.len());
        assert!(outcomes.iter().all(|read| read.read.lease && !read.stale()));
        assert_eq!(
            "invariants=ok",
            raft::invariants_text(&run.cluster).unwrap()
        );
    }

    #[test]
    fn a_slow_leader_clock_beyond_the_bound_breaks_lease_reads_but_not_read_index() {
        let lease = run_at(ReadMode::Lease, Clock::Leader, 100);
        let stale = Reads::of(lease.cluster.network().trace())
            .iter()
            .filter(|read| read.stale())
            .count();
        assert!(stale > 0);
        assert_ne!(
            "invariants=ok",
            raft::invariants_text(&lease.cluster).unwrap()
        );
        let read_index = run_at(ReadMode::ReadIndex, Clock::Leader, 100);
        assert!(Reads::of(read_index.cluster.network().trace())
            .iter()
            .all(|read| !read.stale() && !read.read.lease));
        assert_eq!(
            "invariants=ok",
            raft::invariants_text(&read_index.cluster).unwrap()
        );
    }

    #[test]
    fn fast_follower_clocks_make_the_leader_fall_back_to_rounds() {
        let run = run_at(ReadMode::Lease, Clock::Followers, 4000);
        let outcomes = Reads::of(run.cluster.network().trace());
        assert!(outcomes.iter().any(|read| !read.read.lease));
        assert!(outcomes.iter().all(|read| !read.stale()));
    }
}

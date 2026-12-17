//! The Raft election demo (ADR-0008): five servers elect a leader, the leader crashes at tick 80, and the others
//! elect another by tick 160. With the report every Raft demo shares (Java's `RaftReport`) and the options every
//! Raft demo takes (Java's `raftOptions`).

use super::options::{conditions, number};
use crate::consensus::{invariants, LogEntry, RaftCluster, RaftConfig};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::{trace_format, Mesh, NetworkConditions, Topology};

pub const NAME: &str = "raft-election";
pub const NODES: i32 = 5;
const MINIMUM_NODES: i32 = 3;
pub const LATENCY: i64 = 2;
pub const CRASH_AT: SimTime = SimTime::at(80);
pub const HORIZON: SimTime = SimTime::at(160);
pub const EVENT_BUDGET: i64 = 100_000;

/// Election timeouts of 20 to 40 ticks and heartbeats every 8.
pub fn config() -> RaftConfig {
    RaftConfig::new(20, 40, 8).expect("the demo's timing is valid")
}

/// What the Raft demos take: a configuration, network conditions, and where the servers sit.
#[derive(Debug, Clone)]
pub struct RaftOptions {
    pub config: RaftConfig,
    pub conditions: NetworkConditions,
    pub mesh: Mesh,
    /// The options naming Raft features the port does not run yet, as given.
    pub unported: Vec<String>,
}

const REGIONS: &str = "regions=";
const FAR: &str = "far=";
const MAX_SESSIONS: &str = "maxsessions=";

/// The Raft demos' options, read as Java's `raftOptions` reads them, with its checks and messages, in its order:
/// the Raft options in turn, then the disk's, then the lease bound, then the network conditions, then the regions.
pub fn raft_options(options: &[String]) -> Result<RaftOptions> {
    let mut config = config();
    let mut lease: Option<i32> = None;
    let mut disk: Option<i32> = None;
    let mut persist_later: Option<bool> = None;
    let mut torn: Option<bool> = None;
    let mut placement = Vec::new();
    let mut network = Vec::new();
    let mut features = Vec::new();
    for option in options {
        let value = |key: &str| &option[key.len()..];
        if option.starts_with(REGIONS) || option.starts_with(FAR) {
            placement.push(option.as_str());
            continue;
        }
        if option.starts_with(MAX_SESSIONS) {
            return argument(format!(
                "{option} bounds registered sessions (ADR-0030), and this demo's clients do not register: only \
                 the sessions demo's do, and lab clients with expiry=T"
            ));
        }
        let mut feature = true;
        if option.starts_with("prevote=") {
            config.pre_vote = is_on(option)?;
        } else if option.starts_with("checkquorum=") {
            config.check_quorum = is_on(option)?;
        } else if option.starts_with("leasevote=") {
            config.vote_lease = is_on(option)?;
        } else if option.starts_with("snapshot=") {
            config.snapshot_threshold = number(value("snapshot="))?;
        } else if option.starts_with("expiry=") {
            config.session_timeout = number(value("expiry="))?;
        } else if option.starts_with("batchreads=") {
            config.batch_reads = is_on(option)?;
        } else if option.starts_with("chunk=") {
            config.snapshot_chunk = number(value("chunk="))?;
        } else if option.starts_with("anchor=") {
            config.snapshot_anchor = is_on(option)?;
        } else if option.starts_with("lease=") {
            lease = Some(number(value("lease="))?);
        } else if option.starts_with("disk=") {
            disk = Some(number(value("disk="))?);
        } else if option.starts_with("persist=") {
            persist_later = Some(match value("persist=") {
                "first" => false,
                "later" => true,
                _ => {
                    return argument(format!(
                        "Expected persist=first or persist=later but got {option}"
                    ))
                }
            });
        } else if option.starts_with("torn=") {
            torn = Some(is_on(option)?);
        } else {
            network.push(option.clone());
            feature = false;
        }
        if feature {
            features.push(option.clone());
            // Java's with* methods build a checked configuration at each option.
            config = config.checked()?;
        }
    }
    // ADR-0038: the disk first, since answering early and torn writes need one.
    if let Some(delay) = disk {
        config.disk_delay = delay;
        config = config.checked()?;
    }
    if (persist_later.is_some() || torn.is_some()) && config.disk_delay == 0 {
        return argument("persist= and torn= need a disk: disk=TICKS of at least 1 (ADR-0038)");
    }
    if let Some(later) = persist_later {
        config.persist_later = later;
        config = config.checked()?;
    }
    if let Some(torn) = torn {
        config.torn_writes = torn;
        config = config.checked()?;
    }
    if let Some(bound) = lease {
        config.lease_bound = bound;
        config = config.checked()?;
    }
    let conditions = conditions(&network)?;
    let mesh = mesh(&placement, NODES)?;
    // Name the feature options the port does not run yet, as given; PreVote and CheckQuorum run (R5), whole
    // snapshots (R9), the vote lease (R10), session expiry (R12), the lease bound
    // (R13), batched reads (R14), chunks and the anchor (R19), and the disk (R22).
    let unported = if config.is_ported() {
        Vec::new()
    } else {
        features
            .into_iter()
            .filter(|option| {
                !option.starts_with("prevote=")
                    && !option.starts_with("checkquorum=")
                    && !option.starts_with("snapshot=")
                    && !option.starts_with("leasevote=")
                    && !option.starts_with("expiry=")
                    && !option.starts_with("lease=")
                    && !option.starts_with("batchreads=")
                    && !option.starts_with("chunk=")
                    && !option.starts_with("anchor=")
                    && !option.starts_with("disk=")
                    && !option.starts_with("persist=")
                    && !option.starts_with("torn=")
            })
            .collect()
    };
    Ok(RaftOptions {
        config,
        conditions,
        mesh,
        unported,
    })
}

/// `KEY=on` or `KEY=off`.
pub fn is_on(option: &str) -> Result<bool> {
    let (key, value) = option.split_once('=').expect("options here have a key");
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => argument(format!("Expected {key}=on or {key}=off but got {option}")),
    }
}

/// ADR-0035: `regions=LETTERS far=TICKS`, both or neither, for `servers` servers, with the demos' latency within a
/// region; neither gives the demos' own mesh. Given twice, an option takes its last value.
pub fn mesh(options: &[&str], servers: i32) -> Result<Mesh> {
    let mut regions: Option<&str> = None;
    let mut far: Option<i64> = None;
    for option in options {
        if let Some(letters) = option.strip_prefix(REGIONS) {
            regions = Some(letters);
        } else {
            far = Some(number(&option[FAR.len()..])?);
        }
    }
    match (regions, far) {
        (None, None) => Mesh::uniform(LATENCY),
        (Some(regions), Some(far)) => {
            let count = regions.encode_utf16().count();
            if count != servers as usize {
                return argument(format!(
                    "regions={regions} places {count} servers, not {servers}: one letter per server"
                ));
            }
            Mesh::placed(LATENCY, regions, far)
        }
        _ => argument(
            "Name the servers' regions and the latency between two together, for example regions=abbaa far=8 \
             (ADR-0035)",
        ),
    }
}

/// The scenario's name with its options, as the trace header shows it.
pub fn name(base: &str, config: &RaftConfig, mesh: &Mesh) -> String {
    let mut name = base.to_string();
    let flag = |on: bool, text: &str| if on { text.to_string() } else { String::new() };
    let count = |n: i64, text: &str| {
        if n > 0 {
            format!("-{text}{n}")
        } else {
            String::new()
        }
    };
    name += &flag(config.pre_vote, "-prevote");
    name += &flag(config.check_quorum, "-checkquorum");
    name += &flag(config.vote_lease, "-leasevote");
    name += &count(config.snapshot_threshold.into(), "snapshot");
    name += &count(config.snapshot_chunk.into(), "chunk");
    name += &count(config.session_timeout, "expiry");
    name += &count(config.max_sessions.into(), "maxsessions");
    name += &count(config.lease_bound.into(), "lease");
    name += &flag(config.batch_reads, "-batchreads");
    name += &flag(config.snapshot_anchor, "-anchor");
    name += &count(config.disk_delay.into(), "disk");
    name += &flag(config.persist_later, "-later");
    name += &flag(config.torn_writes, "-torn");
    if mesh.is_placed() {
        name += &format!("-regions-{}-far{}", mesh.regions(), mesh.far());
    }
    name
}

/// The servers on the mesh.
pub fn topology(mesh: &Mesh, servers: i32, clients: i32) -> Result<Topology> {
    if mesh.is_placed() && mesh.regions().encode_utf16().count() != servers as usize {
        return argument(format!(
            "regions={} places {} servers, not {servers}",
            mesh.regions(),
            mesh.regions().encode_utf16().count()
        ));
    }
    mesh.topology(servers + clients, servers)
}

/// A cluster of `nodes` servers for a scenario that needs at least `minimum`.
pub fn cluster(
    scenario: &str,
    nodes: i32,
    minimum: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<RaftCluster> {
    if nodes < minimum {
        return argument(format!(
            "{scenario} needs at least {minimum} nodes, not {nodes}"
        ));
    }
    RaftCluster::new(topology(mesh, nodes, 0)?, config, conditions)
}

/// A finished run: the cluster, the events it ran, and the leader crashed at tick 80, if there was one.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub crashed_leader: Option<NodeId>,
}

pub fn run(
    nodes: i32,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Run> {
    let mut cluster = cluster(NAME, nodes, MINIMUM_NODES, mesh, config, conditions)?;
    let mut events = cluster.network_mut().run_until(CRASH_AT, EVENT_BUDGET)?;
    let leader = cluster.current_leader();
    if let Some(id) = leader {
        cluster.network_mut().schedule_crash(CRASH_AT, id)?;
    }
    events += cluster.network_mut().run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        crashed_leader: leader,
    })
}

/// The demo's trace, report, and verdict.
pub fn render(
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(NODES, mesh, config, conditions)?;
    let mut lines = body(&name(NAME, &config, mesh), &run.cluster, run.events)?;
    let crash = match run.crashed_leader {
        Some(id) => format!("{id}@{}", CRASH_AT.ticks()),
        None => "none".to_string(),
    };
    lines.push(format!(
        "# raft crash={crash} leaders={} {}",
        leaders(&run.cluster),
        invariants_text(&run.cluster)?
    ));
    Ok(lines)
}

/// The trace, its footer, one line per server, and any violations.
pub fn body(scenario: &str, cluster: &RaftCluster, events: u64) -> Result<Vec<String>> {
    let network = cluster.network();
    let mut lines = vec![trace_format::header(
        scenario,
        network.topology(),
        network.conditions(),
    )];
    lines.extend(network.trace().iter().map(trace_format::line));
    lines.push(trace_format::footer(network, "horizon", events));
    for id in cluster.members() {
        let node = cluster.node(id)?;
        let state = node.state();
        let membership = if node.membership() == cluster.bootstrap() {
            String::new()
        } else {
            format!(" membership={}", node.membership())
        };
        let snapshot = node
            .snapshot()
            .map(|snapshot| format!(" snapshot={snapshot}"))
            .unwrap_or_default();
        lines.push(format!(
            "# node {id}{} term={} role={} commit={} applied={}{snapshot}{membership} log={}",
            if network.is_crashed(id) {
                " down"
            } else {
                " up"
            },
            state.term,
            state.role,
            node.commit_index(),
            node.executed_count(),
            entries(node.log())
        ));
    }
    lines.extend(
        cluster
            .violations()?
            .into_iter()
            .map(|violation| format!("# violation {violation}")),
    );
    Ok(lines)
}

/// A log as `term:command,...`, a configuration entry with its membership (`2:config[n1,n2,n3,n4]`); `-` when
/// empty.
pub fn entries(log: &[LogEntry]) -> String {
    if log.is_empty() {
        return "-".to_string();
    }
    let shown: Vec<String> = log
        .iter()
        .map(|entry| match entry.membership() {
            Some(membership) => format!("{}:{}[{membership}]", entry.term(), entry.command()),
            None => format!("{}:{}", entry.term(), entry.command()),
        })
        .collect();
    shown.join(",")
}

/// The first leader of each term: `term1:n1,term2:n2`, or `none`.
pub fn leaders(cluster: &RaftCluster) -> String {
    let leaders = invariants::leaders(cluster.network().trace());
    if leaders.is_empty() {
        return "none".to_string();
    }
    let shown: Vec<String> = leaders
        .iter()
        .map(|(term, id)| format!("term{term}:{id}"))
        .collect();
    shown.join(",")
}

/// `invariants=ok`, or how many violations.
pub fn invariants_text(cluster: &RaftCluster) -> Result<String> {
    let count = cluster.violations()?.len();
    Ok(if count == 0 {
        "invariants=ok".to_string()
    } else {
        format!("invariants={count}-violations")
    })
}

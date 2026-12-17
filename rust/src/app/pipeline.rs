//! v1.11 demonstration (ADR-0022) of a client with writes in flight. Five servers and an exactly-once client on the
//! sixth node that writes `x=1`..`x=16` from [`WRITES_FROM`], with up to `window` writes outstanding, each carrying
//! the client's acknowledged floor when the window is above 1. The summary gives when the client finished, how many
//! writes completed, extra executions, writes executed out of order, and the largest session a server keeps. Ported
//! from `PipelineScenario`. With FIFO order (`fifo=on`, ADR-0028) each write names the one before it while that one
//! has no success, the name ends in `-fifo`, and the summary adds `fifo=on` and the write copies leaders held back.

use super::client_metrics;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{ClientPolicy, Mode, RaftClient, RaftCluster, RaftConfig, RaftNote};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-pipeline";
/// The windows the experiment compares.
pub const WINDOWS: [i32; 4] = [1, 2, 4, 8];
pub const WRITES: usize = 16;
pub const WRITES_FROM: SimTime = SimTime::at(40);
pub const HORIZON: SimTime = SimTime::at(400);
const TIMEOUT: i64 = 20;
const MINIMUM_NODES: i32 = 3;

/// A finished run: the cluster, its event count, and the client.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub client: NodeId,
}

/// `x=1`..`x=16`.
pub fn writes() -> Vec<String> {
    (1..=WRITES).map(|write| format!("x={write}")).collect()
}

/// The window a label names: an integer of at least 1, as Java's `Integer.parseInt` reads one.
pub fn window(label: &str) -> Result<i32> {
    match label.parse::<i32>() {
        Ok(window) if window >= 1 => Ok(window),
        _ => argument(format!(
            "The pipeline demo needs a window of at least 1, not {label}"
        )),
    }
}

pub fn run(
    window: i32,
    fifo: bool,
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
    let policy = ClientPolicy::of(Mode::ExactlyOnce, WRITES_FROM.ticks() as i64, TIMEOUT)?
        .with_window(window)?
        .with_fifo(fifo)?;
    let writes = writes();
    let operations: Vec<&str> = writes.iter().map(String::as_str).collect();
    let mut clients = BTreeMap::new();
    clients.insert(client, RaftClient::new(&servers, &operations, policy)?);
    let mut cluster =
        RaftCluster::with_clients(raft::topology(mesh, nodes, 1)?, config, conditions, clients)?;
    let events = cluster.network_mut().run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        client,
    })
}

/// The trace, per-node states, and the summary.
pub fn render(
    window: i32,
    fifo: bool,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(window, fifo, NODES, mesh, config, conditions)?;
    let cluster = &run.cluster;
    let suffix = if fifo { "-fifo" } else { "" };
    let scenario = raft::name(&format!("{NAME}-{window}{suffix}"), &config, mesh);
    let mut lines = raft::body(&scenario, cluster, run.events)?;
    let reporter = cluster
        .current_leader()
        .unwrap_or_else(|| cluster.members()[0]);
    let x = cluster
        .node(reporter)?
        .values()
        .get("x")
        .cloned()
        .unwrap_or_else(|| "null".to_string());
    lines.push(format!(
        "# pipeline client={} window={window}{} finish={} completed={}/{WRITES} duplicates={} reordered={}{} \
         x@{reporter}={x} session-size={} leaders={} converged={} {}",
        run.client,
        if fifo { " fifo=on" } else { "" },
        client_metrics::finish(cluster).map_or("none".to_string(), |tick| tick.to_string()),
        client_metrics::completed(cluster),
        client_metrics::duplicates(cluster),
        client_metrics::reordered(cluster),
        if fifo {
            format!(" held={}", held(cluster))
        } else {
            String::new()
        },
        client_metrics::session_size(cluster)?,
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

/// ADR-0028: how many write copies leaders held back until the write they name reached their log.
pub fn held(cluster: &RaftCluster) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .filter(|event| matches!(event, TraceEvent::Observed(_, _, RaftNote::RequestHeld(_))))
        .count()
}

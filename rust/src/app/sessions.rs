//! v1.12 demonstration (ADR-0023) of session expiry (Ongaro 2014, §6.3): servers, and registered clients numbered
//! after them, all exactly-once with a retry timeout of 20 ticks. Every fault and input happens at a fixed tick,
//! whatever the clients have done by then:
//!
//! - a steady client, the first after the servers, registers at [`REGISTER_AT`] and keeps alive every
//!   [`KEEP_ALIVE`] ticks, so that the log's time moves;
//! - the next client registers then too, writes `x=1` to `x=5`, keeps alive, and is handed `y=1` at [`Y_AT`] and
//!   `z=1` at [`Z_AT`]; it is cut off from every server from [`CUT_AT`] to [`HEAL_AT`], and after an expiry follows
//!   the demo's policy;
//! - four visitors register at t=40, 60, 80, and 100, write three commands each, and go quiet.
//!
//! The run ends at [`HORIZON`]. Unless a configuration names one, the session timeout is [`EXPIRY`]. The steady
//! client and the visitors register again after an expiry. With `retried`, every client retries its registration and
//! keep-alives like an exactly-once write, and a configuration's `max_sessions` bounds the sessions a server keeps
//! open, evicting the least recently used (ADR-0030). Ported from `SessionsScenario` (ADR-0041).

use super::client;
use super::client_metrics;
use super::raft::{self, EVENT_BUDGET, NODES};
use crate::consensus::{
    AfterExpiry, ClientPolicy, Mode, RaftBody, RaftClient, RaftCluster, RaftConfig, SessionPolicy,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::{Mesh, NetworkConditions};
use std::collections::BTreeMap;

pub const NAME: &str = "raft-sessions";
/// The session timeout of the demo unless one is named: shorter than the cut-off client's silence.
pub const EXPIRY: i64 = 60;
pub const REGISTER_AT: SimTime = SimTime::at(40);
pub const KEEP_ALIVE: i64 = 20;
pub const Y_AT: SimTime = SimTime::at(117);
pub const CUT_AT: SimTime = SimTime::at(120);
pub const HEAL_AT: SimTime = SimTime::at(220);
pub const Z_AT: SimTime = SimTime::at(260);
pub const HORIZON: SimTime = SimTime::at(400);
const TIMEOUT: i64 = 20;
const MINIMUM_NODES: i32 = 3;
/// When each visitor registers; each writes [`VISITOR_WRITES`] commands.
const VISITORS_AT: [i64; 4] = [40, 60, 80, 100];
const VISITOR_WRITES: usize = 3;
const WRITES: usize = 5;

/// A finished run: the cluster, its event count, the steady client, and the client that was cut off.
pub struct Run {
    pub cluster: RaftCluster,
    pub events: u64,
    pub steady: NodeId,
    pub cut_off: NodeId,
}

fn policy(start: i64, session: SessionPolicy) -> Result<ClientPolicy> {
    ClientPolicy::of(Mode::ExactlyOnce, start, TIMEOUT)?.with_session(Some(session))
}

fn client(servers: &[NodeId], operations: &[String], policy: ClientPolicy) -> Result<RaftClient> {
    let operations: Vec<&str> = operations.iter().map(String::as_str).collect();
    RaftClient::new(servers, &operations, policy)
}

/// Runs with `config`'s session timeout and bound as they are: 0 never expires a session. With `retried`, every
/// client retries its registration and keep-alives like an exactly-once write (ADR-0030).
pub fn run(
    after_expiry: AfterExpiry,
    retried: bool,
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
    let keeping_alive =
        SessionPolicy::new(KEEP_ALIVE, AfterExpiry::Reregister)?.with_retries(retried);
    let quiet = SessionPolicy::new(0, AfterExpiry::Reregister)?.with_retries(retried);
    let start = REGISTER_AT.ticks() as i64;
    let mut clients = BTreeMap::new();
    let steady = NodeId::of(nodes as u32 + 1);
    clients.insert(
        steady,
        client(&servers, &[], policy(start, keeping_alive)?)?,
    );
    let cut_off = NodeId::of(nodes as u32 + 2);
    let writes: Vec<String> = (1..=WRITES).map(|write| format!("x={write}")).collect();
    clients.insert(
        cut_off,
        client(
            &servers,
            &writes,
            policy(
                start,
                SessionPolicy::new(KEEP_ALIVE, after_expiry)?.with_retries(retried),
            )?,
        )?,
    );
    for (visitor, at) in VISITORS_AT.iter().enumerate() {
        let id = NodeId::of(nodes as u32 + 3 + visitor as u32);
        let commands: Vec<String> = (1..=VISITOR_WRITES)
            .map(|write| format!("v{}={write}", id.number()))
            .collect();
        clients.insert(id, client(&servers, &commands, policy(*at, quiet)?)?);
    }
    let count = clients.len() as i32;
    let mut cluster = RaftCluster::with_clients(
        raft::topology(mesh, nodes, count)?,
        config,
        conditions,
        clients,
    )?;
    let network = cluster.network_mut();
    network.schedule_input(
        Y_AT,
        cut_off,
        RaftBody::ClientCommand {
            command: "y=1".into(),
        },
    )?;
    network.schedule_partition(CUT_AT, &[cut_off])?;
    network.schedule_heal(HEAL_AT)?;
    network.schedule_input(
        Z_AT,
        cut_off,
        RaftBody::ClientCommand {
            command: "z=1".into(),
        },
    )?;
    let events = network.run_until(HORIZON, EVENT_BUDGET)?;
    Ok(Run {
        cluster,
        events,
        steady,
        cut_off,
    })
}

/// The trace, per-node states, and a summary: the cut-off client's commands and session, and the sessions opened,
/// expired, and still open; with retried requests or a bound (ADR-0030), the registrations applied as copies and the
/// sessions evicted, at their peak, and lost too.
pub fn render(
    after_expiry: AfterExpiry,
    retried: bool,
    mesh: &Mesh,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> Result<Vec<String>> {
    let run = run(after_expiry, retried, NODES, mesh, config, conditions)?;
    let cluster = &run.cluster;
    let scenario = raft::name(
        &format!(
            "{NAME}-{}{}",
            after_expiry.label(),
            if retried { "-retried" } else { "" }
        ),
        &config,
        mesh,
    );
    let mut lines = raft::body(&scenario, cluster, run.events)?;
    let fates: Vec<String> = ["x=5", "y=1", "z=1"]
        .iter()
        .map(|command| {
            format!(
                "{command}:{}:executed={}",
                client::outcome(cluster, command),
                client::executions(cluster, command)
            )
        })
        .collect();
    let (session, stopped) = {
        let clients = cluster.clients();
        let cut_off = &clients[&run.cut_off];
        (cut_off.session(), cut_off.stopped())
    };
    let retention = if retried || config.max_sessions > 0 {
        format!(
            " copies={} evicted={} peak={} lost={}",
            client_metrics::duplicate_registrations(cluster),
            client_metrics::sessions_evicted(cluster),
            client_metrics::sessions_peak(cluster)?,
            client_metrics::sessions_lost(cluster)
        )
    } else {
        String::new()
    };
    lines.push(format!(
        "# sessions client={} policy={}{} expiry={}{} commands={} session={} registrations={} expired={} \
         expired-replies={} live={}{retention} duplicates={} leaders={} converged={} {}",
        run.cut_off,
        after_expiry.label(),
        if retried { " retried=on" } else { "" },
        config.session_timeout,
        if config.max_sessions > 0 {
            format!(" maxsessions={}", config.max_sessions)
        } else {
            String::new()
        },
        fates.join(","),
        if stopped {
            "stopped".to_string()
        } else {
            session.to_string()
        },
        client_metrics::registrations(cluster),
        client_metrics::sessions_expired(cluster),
        client_metrics::expired_replies(cluster),
        client_metrics::sessions_live(cluster)?,
        client_metrics::duplicates(cluster),
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conditions() -> NetworkConditions {
        NetworkConditions::FIXED
    }

    #[test]
    fn the_demo_needs_three_servers() {
        let error = run(
            AfterExpiry::Stop,
            false,
            2,
            &Mesh::uniform(raft::LATENCY).unwrap(),
            raft::config(),
            conditions(),
        )
        .err()
        .unwrap();
        assert_eq!(
            "raft-sessions needs at least 3 nodes, not 2",
            error.to_string()
        );
    }

    #[test]
    fn without_a_timeout_no_session_expires_and_every_command_runs_once() {
        let run = run(
            AfterExpiry::Stop,
            false,
            NODES,
            &Mesh::uniform(raft::LATENCY).unwrap(),
            raft::config(),
            conditions(),
        )
        .unwrap();
        let cluster = &run.cluster;
        assert_eq!(0, client_metrics::sessions_expired(cluster));
        assert_eq!(0, client_metrics::expired_replies(cluster));
        assert_eq!(6, client_metrics::registrations(cluster));
        for command in ["x=5", "y=1", "z=1"] {
            assert_eq!(1, client::executions(cluster, command), "{command}");
        }
        assert!(!cluster.clients()[&run.cut_off].stopped());
        assert_eq!("invariants=ok", raft::invariants_text(cluster).unwrap());
    }
}

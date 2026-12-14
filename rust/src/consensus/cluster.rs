//! A Raft cluster on the simulated network (ADR-0008): one [`RaftNode`] per server, every one an initial member,
//! started at once.

use super::invariants::{self, AppliedState};
use super::node::{RaftNode, Server};
use super::values::{LogEntry, Membership, Raft, RaftConfig, Role};
use crate::core::NodeId;
use crate::error::{argument, Result};
use crate::network::{NetworkConditions, SimulatedNetwork, Topology};
use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub struct RaftCluster {
    network: SimulatedNetwork<Raft>,
    nodes: BTreeMap<NodeId, Rc<RefCell<RaftNode>>>,
    bootstrap: Membership,
    config: RaftConfig,
}

impl RaftCluster {
    /// Every node of the topology a server and an initial member, with an empty log; clocks drift with the
    /// conditions (ADR-0029), then the network starts.
    pub fn new(
        topology: Topology,
        config: RaftConfig,
        conditions: NetworkConditions,
    ) -> Result<RaftCluster> {
        let servers: BTreeSet<NodeId> = topology.nodes().iter().copied().collect();
        if servers.is_empty() {
            return argument("At least one server must be an initial member");
        }
        let bootstrap = Membership::of(servers.iter().copied());
        let mut nodes = BTreeMap::new();
        for &id in &servers {
            let node = RaftNode::new(config, &servers, bootstrap.clone(), Vec::new())?;
            nodes.insert(id, Rc::new(RefCell::new(node)));
        }
        let shared = nodes.clone();
        let mut network = SimulatedNetwork::new(
            topology,
            |id| Box::new(Server(Rc::clone(&shared[&id]))),
            conditions,
        );
        let ids: Vec<NodeId> = servers.iter().copied().collect();
        network.drift_clocks(&ids)?;
        network.start()?;
        Ok(RaftCluster {
            network,
            nodes,
            bootstrap,
            config,
        })
    }

    pub fn network(&self) -> &SimulatedNetwork<Raft> {
        &self.network
    }

    pub fn network_mut(&mut self) -> &mut SimulatedNetwork<Raft> {
        &mut self.network
    }

    pub fn node(&self, id: NodeId) -> Result<Ref<'_, RaftNode>> {
        match self.nodes.get(&id) {
            Some(node) => Ok(node.borrow()),
            None => argument(format!("Unknown node {id}")),
        }
    }

    pub fn members(&self) -> Vec<NodeId> {
        self.nodes.keys().copied().collect()
    }

    pub fn bootstrap(&self) -> &Membership {
        &self.bootstrap
    }

    pub fn config(&self) -> &RaftConfig {
        &self.config
    }

    /// The live leader of the highest term, the first in node order among equals.
    pub fn current_leader(&self) -> Option<NodeId> {
        let mut best = None;
        let mut best_term = -1;
        for (&id, node) in &self.nodes {
            let state = node.borrow().state();
            if !self.network.is_crashed(id) && state.role == Role::Leader && state.term > best_term
            {
                best = Some(id);
                best_term = state.term;
            }
        }
        best
    }

    /// Each server's log as its disk holds it while it is down, else as it is.
    pub fn logs(&self) -> BTreeMap<NodeId, Vec<LogEntry>> {
        self.nodes
            .iter()
            .map(|(&id, node)| {
                let node = node.borrow();
                let log = if self.network.is_crashed(id) {
                    node.stored_log()
                } else {
                    node.log()
                };
                (id, log.to_vec())
            })
            .collect()
    }

    pub fn snapshot_indexes(&self) -> BTreeMap<NodeId, i64> {
        self.nodes
            .iter()
            .map(|(&id, node)| (id, node.borrow().snapshot_index()))
            .collect()
    }

    /// Trace-order violations, then final-log violations, then final-state violations (ADR-0034).
    pub fn violations(&self) -> Result<Vec<String>> {
        let trace = self.network.trace();
        let bootstraps: BTreeMap<NodeId, Membership> = self
            .nodes
            .keys()
            .map(|&id| {
                let own = if self.bootstrap.contains(id) {
                    self.bootstrap.clone()
                } else {
                    Membership::EMPTY
                };
                (id, own)
            })
            .collect();
        let mut all = invariants::violations(trace, &bootstraps)?;
        all.extend(invariants::log_violations(
            &self.logs(),
            &self.snapshot_indexes(),
            &self.bootstrap,
            trace,
        )?);
        let mut applied = BTreeMap::new();
        let mut states = BTreeMap::new();
        for (&id, node) in &self.nodes {
            let node = node.borrow();
            applied.insert(id, node.applied_index());
            states.insert(
                id,
                AppliedState {
                    values: node.values().clone(),
                    executed: node.executed_count(),
                },
            );
        }
        all.extend(invariants::state_violations(&applied, &states)?);
        Ok(all)
    }
}

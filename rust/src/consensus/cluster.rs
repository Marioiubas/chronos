//! A Raft cluster on the simulated network (ADR-0008): one [`RaftNode`] per server, every one an initial member but
//! the spares given to [`RaftCluster::with_spares`] (ADR-0021), and the clients on their own nodes (ADR-0016), started
//! at once.

use super::client::{Client, RaftClient};
use super::invariants;
use super::node::{RaftNode, Server};
use super::setup::{ClusterSetup, SetupClient};
use super::values::{Listed, LogEntry, Membership, Raft, RaftConfig, Role};
use crate::core::NodeId;
use crate::error::{argument, Result};
use crate::network::{NetworkConditions, NodeBehavior, SimulatedNetwork, Topology};
use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub struct RaftCluster {
    network: SimulatedNetwork<Raft>,
    nodes: BTreeMap<NodeId, Rc<RefCell<RaftNode>>>,
    clients: BTreeMap<NodeId, Rc<RefCell<RaftClient>>>,
    bootstrap: Membership,
    config: RaftConfig,
    setup: ClusterSetup,
}

impl RaftCluster {
    /// Every node of the topology a server and an initial member, with an empty log; clocks drift with the
    /// conditions (ADR-0029), then the network starts.
    pub fn new(
        topology: Topology,
        config: RaftConfig,
        conditions: NetworkConditions,
    ) -> Result<RaftCluster> {
        RaftCluster::with_clients(topology, config, conditions, BTreeMap::new())
    }

    /// Like [`new`](Self::new), with `clients` on their nodes (ADR-0016); every other node is a server. Each client
    /// must know exactly the servers. Only the servers' clocks drift: a client's stays exact (ADR-0029).
    pub fn with_clients(
        topology: Topology,
        config: RaftConfig,
        conditions: NetworkConditions,
        clients: BTreeMap<NodeId, RaftClient>,
    ) -> Result<RaftCluster> {
        RaftCluster::with_spares(topology, config, conditions, clients, &[])
    }

    /// Like [`with_clients`](Self::with_clients), with `spares`: servers outside the initial membership, with an
    /// empty membership and log (ADR-0021). At least one server must be a member. Each client's servers must be every
    /// server, spares included.
    pub fn with_spares(
        topology: Topology,
        config: RaftConfig,
        conditions: NetworkConditions,
        clients: BTreeMap<NodeId, RaftClient>,
        spares: &[NodeId],
    ) -> Result<RaftCluster> {
        let mut servers: BTreeSet<NodeId> = topology.nodes().iter().copied().collect();
        for id in clients.keys() {
            servers.remove(id);
        }
        let listed: Vec<NodeId> = servers.iter().copied().collect();
        for (&id, client) in &clients {
            if !topology.contains(id) {
                return argument(format!("Client on unknown node {id}"));
            }
            if client.servers() != listed.as_slice() {
                return argument(format!(
                    "Client {id} must know exactly the servers {}",
                    Listed(&listed)
                ));
            }
        }
        let mut initial = servers.clone();
        for id in spares {
            if !initial.remove(id) {
                return argument(format!("Spare {id} is not a server"));
            }
        }
        if initial.is_empty() {
            return argument("At least one server must be an initial member");
        }
        let bootstrap = Membership::of(initial);
        let mut nodes = BTreeMap::new();
        for &id in &servers {
            let own = if bootstrap.contains(id) {
                bootstrap.clone()
            } else {
                Membership::EMPTY
            };
            let node = RaftNode::new(config, &servers, own, Vec::new())?;
            nodes.insert(id, Rc::new(RefCell::new(node)));
        }
        // ADR-0039: the clients' operations before the start, so that the same cluster can be built again.
        let client_setups = clients
            .iter()
            .map(|(&id, client)| {
                let setup = SetupClient {
                    operations: client.operations().to_vec(),
                    policy: client.policy(),
                };
                (id, setup)
            })
            .collect();
        let setup = ClusterSetup::new(
            topology.nodes().to_vec(),
            topology.links().to_vec(),
            config,
            conditions,
            client_setups,
            spares,
        )?;
        let clients: BTreeMap<NodeId, Rc<RefCell<RaftClient>>> = clients
            .into_iter()
            .map(|(id, client)| (id, Rc::new(RefCell::new(client))))
            .collect();
        let shared_nodes = nodes.clone();
        let shared_clients = clients.clone();
        let mut network = SimulatedNetwork::new(
            topology,
            |id| -> Box<dyn NodeBehavior<Raft>> {
                match shared_clients.get(&id) {
                    Some(client) => Box::new(Client(Rc::clone(client))),
                    None => Box::new(Server(Rc::clone(&shared_nodes[&id]))),
                }
            },
            conditions,
        );
        network.drift_clocks(&listed)?;
        network.start()?;
        Ok(RaftCluster {
            network,
            nodes,
            clients,
            bootstrap,
            config,
            setup,
        })
    }

    /// The cluster `setup` describes, built as it was (ADR-0039): its clients with their operations and policies,
    /// every one knowing the setup's servers, and its spares.
    pub fn of(setup: &ClusterSetup) -> Result<RaftCluster> {
        let servers = setup.servers();
        let mut clients = BTreeMap::new();
        for (&node, client) in setup.clients() {
            let operations: Vec<&str> = client.operations.iter().map(String::as_str).collect();
            clients.insert(node, RaftClient::new(&servers, &operations, client.policy)?);
        }
        RaftCluster::with_spares(
            setup.topology()?,
            *setup.config(),
            *setup.conditions(),
            clients,
            setup.spares(),
        )
    }

    /// How this cluster was built (ADR-0039), from which [`of`](Self::of) builds it again; with the network's
    /// controls it is everything a run file needs to replay the run.
    pub fn setup(&self) -> &ClusterSetup {
        &self.setup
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

    /// The clients, by node (ADR-0016).
    pub fn clients(&self) -> BTreeMap<NodeId, Ref<'_, RaftClient>> {
        self.clients
            .iter()
            .map(|(&id, client)| (id, client.borrow()))
            .collect()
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
        let all: Vec<NodeId> = self.nodes.keys().copied().collect();
        self.current_leader_among(&all)
            .expect("every node of the cluster is known to it")
    }

    /// Like [`current_leader`](Self::current_leader), but only among `candidates`, such as one side of a
    /// partition.
    pub fn current_leader_among(&self, candidates: &[NodeId]) -> Result<Option<NodeId>> {
        let ordered: BTreeSet<NodeId> = candidates.iter().copied().collect();
        let mut best = None;
        let mut best_term = -1;
        for id in ordered {
            let Some(node) = self.nodes.get(&id) else {
                return argument(format!("Unknown node {id}"));
            };
            let state = node.borrow().state();
            if !self.network.is_crashed(id) && state.role == Role::Leader && state.term > best_term
            {
                best = Some(id);
                best_term = state.term;
            }
        }
        Ok(best)
    }

    /// The membership the trace committed last, or the bootstrap one.
    pub fn committed_membership(&self) -> Membership {
        invariants::committed_membership(self.network.trace(), &self.bootstrap)
    }

    /// True when every member of the committed membership has the same last index and term, has applied through
    /// it, and holds the same entry wherever two members both keep one (ADR-0020).
    pub fn converged(&self) -> Result<bool> {
        let members = self.committed_membership().members();
        let counted: Vec<Ref<'_, RaftNode>> = members
            .iter()
            .map(|&id| self.node(id))
            .collect::<Result<_>>()?;
        // The member keeping the most entries keeps every index any other member keeps; the first among equals.
        let Some(longest) = counted.iter().min_by_key(|node| node.snapshot_index()) else {
            return argument("A committed membership has members");
        };
        for node in &counted {
            if node.last()? != longest.last()? || node.applied_index() != node.last_index() {
                return Ok(false);
            }
            let skipped = (node.snapshot_index() - longest.snapshot_index()) as usize;
            if node.log() != &longest.log()[skipped..] {
                return Ok(false);
            }
        }
        Ok(true)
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
            .map(|(&id, node)| {
                let node = node.borrow();
                let index = if self.network.is_crashed(id) {
                    node.stored_snapshot_index()
                } else {
                    node.snapshot_index()
                };
                (id, index)
            })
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
            states.insert(id, node.applied_state());
        }
        all.extend(invariants::state_violations(&applied, &states)?);
        Ok(all)
    }
}

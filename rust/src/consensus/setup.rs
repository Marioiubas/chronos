//! How a [`RaftCluster`](super::RaftCluster) was built, as data (ADR-0039), ported from Java's `ClusterSetup`: its
//! nodes and links, the configuration every server runs, the network conditions (with the seed), each client's
//! operations at the start and its policy, and the spares outside the initial membership. Every other node is a
//! server. [`RaftCluster::of`](super::RaftCluster::of) builds the same cluster again;
//! [`RaftCluster::setup`](super::RaftCluster::setup) gives it back.

use super::client::ClientPolicy;
use super::values::RaftConfig;
use crate::core::NodeId;
use crate::error::{argument, Result};
use crate::network::{Link, NetworkConditions, Topology};
use std::collections::{BTreeMap, BTreeSet};

/// A client's operations when the cluster was built, in order, and its policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupClient {
    pub operations: Vec<String>,
    pub policy: ClientPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterSetup {
    nodes: Vec<NodeId>,
    links: Vec<Link>,
    config: RaftConfig,
    conditions: NetworkConditions,
    clients: BTreeMap<NodeId, SetupClient>,
    spares: Vec<NodeId>,
}

impl ClusterSetup {
    /// Java's compact constructor: the spares sorted and distinct; the nodes distinct and in order, every client on
    /// one of them, and every spare a node that is not a client.
    pub fn new(
        nodes: Vec<NodeId>,
        links: Vec<Link>,
        config: RaftConfig,
        conditions: NetworkConditions,
        clients: BTreeMap<NodeId, SetupClient>,
        spares: &[NodeId],
    ) -> Result<ClusterSetup> {
        let spares: Vec<NodeId> = spares
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let ordered: Vec<NodeId> = nodes
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if nodes != ordered {
            return argument(format!(
                "Nodes are distinct and in order: [{}]",
                nodes
                    .iter()
                    .map(NodeId::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        for client in clients.keys() {
            if !nodes.contains(client) {
                return argument(format!("Client on unknown node {client}"));
            }
        }
        for spare in &spares {
            if !nodes.contains(spare) || clients.contains_key(spare) {
                return argument(format!("Spare {spare} is not a server"));
            }
        }
        Ok(ClusterSetup {
            nodes,
            links,
            config,
            conditions,
            clients,
            spares,
        })
    }

    pub fn nodes(&self) -> &[NodeId] {
        &self.nodes
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    pub fn config(&self) -> &RaftConfig {
        &self.config
    }

    pub fn conditions(&self) -> &NetworkConditions {
        &self.conditions
    }

    pub fn clients(&self) -> &BTreeMap<NodeId, SetupClient> {
        &self.clients
    }

    pub fn spares(&self) -> &[NodeId] {
        &self.spares
    }

    /// The nodes linked as [`links`](Self::links) says.
    pub fn topology(&self) -> Result<Topology> {
        Topology::of(&self.nodes, &self.links)
    }

    /// Every node that is not a client, spares included, in order.
    pub fn servers(&self) -> Vec<NodeId> {
        self.nodes
            .iter()
            .copied()
            .filter(|node| !self.clients.contains_key(node))
            .collect()
    }
}

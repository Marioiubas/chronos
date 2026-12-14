//! Immutable topologies (ADR-0006) and the full mesh with optional regions (ADR-0035).

use super::Link;
use crate::core::NodeId;
use crate::error::{argument, state, Result};
use std::collections::BTreeMap;

/// Nodes and one-way links with latencies, kept in node order so that every iteration is deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topology {
    latencies: BTreeMap<NodeId, BTreeMap<NodeId, i64>>,
    nodes: Vec<NodeId>,
    links: Vec<Link>,
}

impl Topology {
    /// A topology of distinct nodes and distinct links between them.
    pub fn of(nodes: &[NodeId], links: &[Link]) -> Result<Topology> {
        let mut latencies: BTreeMap<NodeId, BTreeMap<NodeId, i64>> = BTreeMap::new();
        for &node in nodes {
            if latencies.insert(node, BTreeMap::new()).is_some() {
                return argument(format!("Duplicate node {node}"));
            }
        }
        if latencies.is_empty() {
            return argument("A topology needs at least one node");
        }
        for link in links {
            if !latencies.contains_key(&link.to()) || !latencies.contains_key(&link.from()) {
                return argument(format!("Link endpoint is not a topology node: {link}"));
            }
            let outgoing = latencies.get_mut(&link.from()).expect("checked above");
            if outgoing.contains_key(&link.to()) {
                return argument(format!("Duplicate link {}->{}", link.from(), link.to()));
            }
            outgoing.insert(link.to(), link.latency_ticks());
        }
        let nodes = latencies.keys().copied().collect();
        let mut sorted = Vec::new();
        for (&from, outgoing) in &latencies {
            for (&to, &latency) in outgoing {
                sorted.push(Link::new(from, to, latency)?);
            }
        }
        Ok(Topology {
            latencies,
            nodes,
            links: sorted,
        })
    }

    /// Nodes n1..nN with a link of one latency between every two, in both directions.
    pub fn full_mesh(node_count: i32, latency_ticks: i64) -> Result<Topology> {
        if node_count < 1 {
            return argument("A topology needs at least one node");
        }
        let nodes: Vec<NodeId> = (1..=node_count as u32).map(NodeId::of).collect();
        let mut links = Vec::new();
        for &from in &nodes {
            for &to in &nodes {
                if from != to {
                    links.push(Link::new(from, to, latency_ticks)?);
                }
            }
        }
        Topology::of(&nodes, &links)
    }

    /// The nodes in ascending order.
    pub fn nodes(&self) -> &[NodeId] {
        &self.nodes
    }

    /// The links ordered by source, then destination.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    pub fn contains(&self, node: NodeId) -> bool {
        self.latencies.contains_key(&node)
    }

    /// The nodes this node has a link to, in ascending order.
    pub fn neighbors(&self, node: NodeId) -> Result<Vec<NodeId>> {
        Ok(self.outgoing(node)?.keys().copied().collect())
    }

    /// The latency of the link from `from` to `to`, or `None` when there is no such link.
    pub fn latency(&self, from: NodeId, to: NodeId) -> Result<Option<i64>> {
        let outgoing = self.outgoing(from)?;
        if !self.contains(to) {
            return argument(format!("Unknown node {to}"));
        }
        Ok(outgoing.get(&to).copied())
    }

    fn outgoing(&self, node: NodeId) -> Result<&BTreeMap<NodeId, i64>> {
        match self.latencies.get(&node) {
            Some(outgoing) => Ok(outgoing),
            None => argument(format!("Unknown node {node}")),
        }
    }
}

/// The latency of every link of a full mesh (ADR-0035). Without regions every link takes `latency` ticks. With
/// regions, the first `regions.len()` nodes sit in the regions their letters name, in node order, and each later
/// node in the region of one of the first `cycle` nodes, in turn; two nodes in one region are `latency` ticks
/// apart, two in different regions `far` ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mesh {
    latency: i64,
    regions: String,
    far: i64,
}

impl Mesh {
    pub fn new(latency: i64, regions: &str, far: i64) -> Result<Mesh> {
        if latency < 1 {
            return argument("Link latency must be at least one tick");
        }
        if !regions.chars().all(|c| c.is_ascii_lowercase()) {
            return argument(format!(
                "Regions are lowercase letters, one per node, not {regions}"
            ));
        }
        if regions.is_empty() && far != latency {
            return argument("Without regions every link takes the latency");
        }
        if far < latency {
            return argument(format!(
                "A link between regions takes at least the latency within one, {latency} ticks, not {far}"
            ));
        }
        Ok(Mesh {
            latency,
            regions: regions.to_string(),
            far,
        })
    }

    /// Every link takes `latency` ticks, as before ADR-0035.
    pub fn uniform(latency: i64) -> Result<Mesh> {
        Mesh::new(latency, "", latency)
    }

    /// Nodes in `regions`, `latency` ticks apart within a region and `far` between two.
    pub fn placed(latency: i64, regions: &str, far: i64) -> Result<Mesh> {
        if regions.is_empty() {
            return argument("Name the region of each node, for example abbaa");
        }
        Mesh::new(latency, regions, far)
    }

    pub fn latency_ticks(&self) -> i64 {
        self.latency
    }

    pub fn regions(&self) -> &str {
        &self.regions
    }

    pub fn far(&self) -> i64 {
        self.far
    }

    pub fn is_placed(&self) -> bool {
        !self.regions.is_empty()
    }

    /// The region of node `number` (from 1) among nodes whose later ones follow the first `cycle`.
    pub fn region_of(&self, number: i32, cycle: i32) -> Result<char> {
        if !self.is_placed() {
            return state("A mesh without regions places nobody");
        }
        let named = self.regions.len() as i32;
        if number < 1 || cycle < 1 || cycle > named {
            return argument(format!(
                "No node {number} following the first {cycle} of {}",
                self.regions
            ));
        }
        let index = if number <= named {
            number - 1
        } else {
            (number - named - 1) % cycle
        };
        Ok(self.regions.as_bytes()[index as usize] as char)
    }

    /// The latency of the link between two different nodes.
    pub fn latency(&self, from: i32, to: i32, cycle: i32) -> Result<i64> {
        if from == to {
            return argument("A link joins two different nodes");
        }
        if !self.is_placed() || self.region_of(from, cycle)? == self.region_of(to, cycle)? {
            Ok(self.latency)
        } else {
            Ok(self.far)
        }
    }

    /// The full mesh of `nodes` nodes with these latencies.
    pub fn topology(&self, nodes: i32, cycle: i32) -> Result<Topology> {
        if !self.is_placed() {
            return Topology::full_mesh(nodes, self.latency);
        }
        if (nodes as usize) < self.regions.len() {
            return argument(format!(
                "The mesh places {} nodes, more than {nodes}",
                self.regions.len()
            ));
        }
        let ids: Vec<NodeId> = (1..=nodes as u32).map(NodeId::of).collect();
        let mut links = Vec::new();
        for from in 1..=nodes {
            for to in 1..=nodes {
                if from != to {
                    links.push(Link::new(
                        NodeId::of(from as u32),
                        NodeId::of(to as u32),
                        self.latency(from, to, cycle)?,
                    )?);
                }
            }
        }
        Topology::of(&ids, &links)
    }
}

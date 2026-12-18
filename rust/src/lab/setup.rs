//! The cluster a lab session runs (ADR-0010), the port of Java's `LabSetup`: `nodes` Raft members on a mesh whose links
//! have `latency` ticks, with the given timing and network conditions; since ADR-0022 `clients` after the servers,
//! with their read mode and window; since ADR-0026 `spares` after the members; since ADR-0028 FIFO order; since
//! ADR-0035 the servers in `regions` with `far` ticks between two; since ADR-0036 clients that track what they have seen.

use crate::consensus::{
    AfterExpiry, ClientPolicy, ClusterSetup, Mode, RaftCluster, RaftConfig, ReadMode,
    SessionPolicy, SetupClient,
};
use crate::core::NodeId;
use crate::error::{argument, Result};
use crate::network::{Mesh, NetworkConditions, Topology};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct LabSetup {
    pub nodes: i32,
    pub latency: i64,
    pub config: RaftConfig,
    pub conditions: NetworkConditions,
    pub clients: i32,
    pub reads: ReadMode,
    pub window: i32,
    pub spares: i32,
    pub fifo: bool,
    pub regions: String,
    pub far: i64,
    pub seen: bool,
}

impl LabSetup {
    /// Java's compact constructor: the same checks in the same order.
    pub fn checked(self) -> Result<LabSetup> {
        if self.nodes < 1 || self.latency < 1 {
            return argument("A lab needs at least one node and latency >= 1");
        }
        if self.clients < 0 || self.window < 1 {
            return argument("A lab has no clients or more, each with a window of at least 1");
        }
        if self.clients == 0 && (self.reads != ReadMode::ReadIndex || self.window != 1) {
            return argument("A read mode or a window needs clients");
        }
        if self.spares < 0 {
            return argument(format!("A lab has no spares or more, not {}", self.spares));
        }
        if self.fifo && self.clients == 0 {
            return argument("FIFO order needs clients (ADR-0028)");
        }
        if self.seen && self.clients == 0 {
            return argument("Tracking what clients have seen needs clients (ADR-0036)");
        }
        if self.config.max_sessions > 0 && (self.clients == 0 || self.config.session_timeout == 0) {
            return argument(format!(
                "maxsessions={} needs clients and expiry=T in the lab: only lab clients register, and only with a \
                 session timeout (ADR-0023, ADR-0030)",
                self.config.max_sessions
            ));
        }
        let placed = self.mesh()?; // validates the letters and the latencies (ADR-0035)
        let letters = self.regions.encode_utf16().count() as i64;
        let servers = self.nodes as i64 + self.spares as i64;
        if placed.is_placed() && letters != servers {
            return argument(format!(
                "regions={} places {letters} servers, not {servers}{}",
                self.regions,
                if self.spares > 0 {
                    " (the members, then the spares)"
                } else {
                    ""
                }
            ));
        }
        Ok(self)
    }

    /// The links between its nodes: one latency, or regions (ADR-0035).
    pub fn mesh(&self) -> Result<Mesh> {
        Mesh::new(self.latency, &self.regions, self.far)
    }

    /// The servers and then the clients; with regions, each client with the member it reads at (ADR-0035).
    pub fn topology(&self) -> Result<Topology> {
        self.mesh()?
            .topology(self.nodes + self.spares + self.clients, self.nodes)
    }

    /// Every server: the members, then the spares.
    pub fn servers(&self) -> Vec<NodeId> {
        numbered(1, self.nodes + self.spares)
    }

    /// The spares, after the members (ADR-0026).
    pub fn spare_nodes(&self) -> Vec<NodeId> {
        numbered(self.nodes + 1, self.nodes + self.spares)
    }

    /// The client nodes, after the servers.
    pub fn client_nodes(&self) -> Vec<NodeId> {
        numbered(
            self.nodes + self.spares + 1,
            self.nodes + self.spares + self.clients,
        )
    }

    /// Whether `node` is one of the clients.
    pub fn is_client(&self, node: NodeId) -> bool {
        let number = node.number() as i64;
        let first = self.nodes as i64 + self.spares as i64;
        number > first && number <= first + self.clients as i64
    }

    /// The cluster this setup builds (ADR-0039's `ClusterSetup`, built at once): client `i` with no operations and
    /// [`policy`](Self::policy)`(i)`, and the spares.
    pub fn cluster(&self) -> Result<RaftCluster> {
        RaftCluster::of(&self.cluster_setup()?)
    }

    /// The setup of the cluster this lab header builds, as data (ADR-0039).
    pub fn cluster_setup(&self) -> Result<ClusterSetup> {
        let mut clients = BTreeMap::new();
        for (i, node) in self.client_nodes().into_iter().enumerate() {
            let setup = SetupClient {
                operations: Vec::new(),
                policy: self.policy(i as i32 + 1)?,
            };
            clients.insert(node, setup);
        }
        let links = self.topology()?;
        ClusterSetup::new(
            links.nodes().to_vec(),
            links.links().to_vec(),
            self.config,
            self.conditions,
            clients,
            &self.spare_nodes(),
        )
    }

    /// The policy of lab client `i`, from 1: exactly once, a retry timeout of the maximum election timeout, the
    /// window, FIFO order, tracking, a session kept alive every half timeout when there is a timeout, and reads at
    /// home server ((i - 1) mod nodes) + 1 in the modes that read at one.
    pub fn policy(&self, i: i32) -> Result<ClientPolicy> {
        if i < 1 || i > self.clients {
            return argument(format!("No lab client {i} among {}", self.clients));
        }
        let mut policy = ClientPolicy::of(Mode::ExactlyOnce, 1, self.config.election_timeout_max)?
            .with_window(self.window)?
            .with_fifo(self.fifo)?
            .with_seen(self.seen)?;
        if self.config.session_timeout > 0 {
            policy = policy.with_session(Some(SessionPolicy::new(
                self.config.session_timeout / 2,
                AfterExpiry::Stop,
            )?))?;
        }
        if self.reads.reads_at_home() {
            let home = NodeId::new(((i - 1) % self.nodes + 1) as i64)?;
            policy.reading_at_in(home, self.reads)
        } else {
            policy.with_reads(self.reads)
        }
    }

    /// The same setup on another cluster: its nodes, links (ADR-0035), timing, and conditions; the clients, read
    /// mode, window, FIFO order, spares, and tracking kept.
    pub fn on(
        &self,
        servers: i32,
        links: &Mesh,
        timing: RaftConfig,
        conditions: NetworkConditions,
    ) -> Result<LabSetup> {
        LabSetup {
            nodes: servers,
            latency: links.latency_ticks(),
            config: timing,
            conditions,
            regions: links.regions().to_string(),
            far: links.far(),
            ..self.clone()
        }
        .checked()
    }
}

fn numbered(from: i32, to: i32) -> Vec<NodeId> {
    (from..=to)
        .map(|number| NodeId::of(number as u32))
        .collect()
}

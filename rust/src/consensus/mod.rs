//! Raft (ADR-0008, ADR-0009): servers, clients (ADR-0016), the cluster that runs them on the simulated network, and
//! the invariants checked over a run. R3 ported the core algorithm, R5 PreVote and CheckQuorum, and R6 the clients
//! (ADR-0041).

mod client;
#[cfg(test)]
mod client_tests;
mod cluster;
pub mod invariants;
mod node;
#[cfg(test)]
mod tests;
mod values;

pub use client::{
    is_read, ClientPolicy, Mode, Outcome, RaftClient, READ_PREFIX, REQUEST_TIMER, START_TIMER,
};
pub use cluster::RaftCluster;
pub use node::{RaftNode, ELECTION_TIMER, HEARTBEAT_TIMER, MAX_ENTRIES_PER_MESSAGE, QUORUM_TIMER};
pub use values::{
    LogEntry, LogPosition, Membership, Raft, RaftBody, RaftConfig, RaftNote, RaftState, RequestId,
    Role, KEEPALIVE, NOOP,
};

//! Raft (ADR-0008, ADR-0009): servers, the cluster that runs them on the simulated network, and the invariants
//! checked over a run. R3 ports the core algorithm with every option off (ADR-0041).

mod cluster;
pub mod invariants;
mod node;
#[cfg(test)]
mod tests;
mod values;

pub use cluster::RaftCluster;
pub use node::{
    RaftNode, ELECTION_TIMER, HEARTBEAT_TIMER, MAX_ENTRIES_PER_MESSAGE, NOOP, QUORUM_TIMER,
};
pub use values::{
    LogEntry, LogPosition, Membership, Raft, RaftBody, RaftConfig, RaftNote, RaftState, Role,
};

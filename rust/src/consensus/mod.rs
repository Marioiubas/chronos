//! Raft (ADR-0008, ADR-0009): servers, clients (ADR-0016), the cluster that runs them on the simulated network, and
//! the invariants checked over a run. R3 ported the core algorithm, R5 PreVote and CheckQuorum, R6 the clients, R7
//! their reads at the leader, R8 leadership transfer, R9 snapshots and log compaction, and R10 membership changes
//! (ADR-0041).

mod client;
#[cfg(test)]
mod client_tests;
mod cluster;
pub mod invariants;
mod node;
mod reads;
mod snapshot;
#[cfg(test)]
mod tests;
mod transfers;
mod values;

pub use client::{
    is_read, ClientPolicy, Mode, Outcome, RaftClient, READ_PREFIX, REQUEST_TIMER, START_TIMER,
};
pub use cluster::RaftCluster;
pub use node::{
    RaftNode, CATCHUP_ROUNDS, CATCHUP_TIMER, ELECTION_TIMER, HEARTBEAT_TIMER,
    MAX_ENTRIES_PER_MESSAGE, QUORUM_TIMER, READ_INDEX_TIMER, TRANSFER_TIMER,
};
pub use reads::{ReadOutcome, Reads};
pub use snapshot::{ranges, Snapshot};
pub use transfers::{transfers, TransferOutcome, TransferResult};
pub use values::snapshot_note;
pub use values::{
    require_key, server_made, value_of, AbortReason, ChangeRefusal, LogEntry, LogPosition,
    Membership, MembershipChange, QueryAnswered, Raft, RaftBody, RaftConfig, RaftNote, RaftState,
    ReadMode, RequestId, Role, SnapshotEvent, TransferRefusal, CONFIG, KEEPALIVE, NOOP,
};

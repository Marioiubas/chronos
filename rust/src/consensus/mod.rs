//! Raft (ADR-0008, ADR-0009): servers, clients (ADR-0016), the cluster that runs them on the simulated network, and
//! the invariants checked over a run. R3 ported the core algorithm, R5 PreVote and CheckQuorum, R6 the clients, R7
//! their reads at the leader, R8 leadership transfer, R9 snapshots and log compaction, R10 membership changes, R11 client
//! features, R12 session expiry, R13 lease reads, and, after the milestones of the later releases, R22 disks (ADR-0041).

mod client;
#[cfg(test)]
mod client_tests;
mod cluster;
mod disk;
pub mod invariants;
mod node;
mod reads;
mod sessions;
mod setup;
mod snapshot;
#[cfg(test)]
mod tests;
mod transfers;
mod values;

pub use client::{
    is_read, AfterExpiry, ClientPolicy, Mode, Outcome, RaftClient, SessionPolicy,
    KEEPALIVE_RETRY_TIMER, KEEPALIVE_TIMER, READ_PREFIX, REGISTER_TIMER, REQUEST_TIMER,
    START_TIMER,
};
pub use cluster::RaftCluster;
pub use node::{
    RaftNode, CATCHUP_ROUNDS, CATCHUP_TIMER, ELECTION_TIMER, HEARTBEAT_TIMER,
    MAX_ENTRIES_PER_MESSAGE, QUORUM_TIMER, READ_INDEX_TIMER, SYNC_TIMER, TRANSFER_TIMER,
};
pub use reads::{Before, ReadOutcome, Reads};
pub use sessions::{Sessions, Verdict};
pub use setup::{ClusterSetup, SetupClient};
pub use snapshot::{ranges, RegisteredSession, Snapshot};
pub use transfers::{transfers, TransferOutcome, TransferResult};
pub use values::{disk_restored, query_held, request_held, snapshot_note};
pub use values::{
    require_key, server_made, value_of, AbortReason, AutoTransferRefusal, CatchUpRefusal,
    ChangeRefusal, LogEntry, LogPosition, Membership, MembershipChange, QueryAnswered, Raft,
    RaftBody, RaftConfig, RaftNote, RaftState, ReadMode, RequestId, Role, SnapshotEvent,
    TransferRefusal, CONFIG, KEEPALIVE, NOOP, REGISTER,
};

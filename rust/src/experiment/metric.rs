//! The whole-number measurements of one run (ADR-0011), ported from Java's `Metric`: counts, or ticks of logical
//! time. Ticks are not seconds, and none of these is a performance benchmark. Every group but [`Group::Run`] is a
//! column only in plans that ask for it with a `metrics LABEL` line.

use crate::error::{argument, Result};

/// Which metrics a plan gets: always [`Group::Run`]; each other group with the plan line `metrics LABEL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Run,
    Clients,
    Reads,
    Transfers,
    Snapshots,
    Membership,
    Sessions,
    Load,
    Expiry,
    Lease,
    Rounds,
    Fifo,
    Clocks,
    Retention,
    Sizes,
    Places,
    Seen,
    Disk,
}

impl Group {
    /// Every group, in Java's declaration order.
    pub const ALL: [Group; 18] = [
        Group::Run,
        Group::Clients,
        Group::Reads,
        Group::Transfers,
        Group::Snapshots,
        Group::Membership,
        Group::Sessions,
        Group::Load,
        Group::Expiry,
        Group::Lease,
        Group::Rounds,
        Group::Fifo,
        Group::Clocks,
        Group::Retention,
        Group::Sizes,
        Group::Places,
        Group::Seen,
        Group::Disk,
    ];

    /// The name a `metrics` line uses, for example `clients`.
    pub fn label(self) -> &'static str {
        match self {
            Group::Run => "run",
            Group::Clients => "clients",
            Group::Reads => "reads",
            Group::Transfers => "transfers",
            Group::Snapshots => "snapshots",
            Group::Membership => "membership",
            Group::Sessions => "sessions",
            Group::Load => "load",
            Group::Expiry => "expiry",
            Group::Lease => "lease",
            Group::Rounds => "rounds",
            Group::Fifo => "fifo",
            Group::Clocks => "clocks",
            Group::Retention => "retention",
            Group::Sizes => "sizes",
            Group::Places => "places",
            Group::Seen => "seen",
            Group::Disk => "disk",
        }
    }
}

macro_rules! metrics {
    ($($variant:ident $column:literal $group:ident,)*) => {
        /// One metric; its doc lives with Java's `Metric`, whose order this keeps (the order of a plan's columns).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Metric {
            $($variant,)*
        }

        impl Metric {
            /// Every metric, in Java's declaration order.
            pub const ALL: &'static [Metric] = &[$(Metric::$variant,)*];

            /// The CSV column and plan name, for example `first_leader_tick`.
            pub fn column(self) -> &'static str {
                match self {
                    $(Metric::$variant => $column,)*
                }
            }

            /// The group whose plan line reports this metric.
            pub fn group(self) -> Group {
                match self {
                    $(Metric::$variant => Group::$group,)*
                }
            }
        }
    };
}

metrics! {
    Events "events" Run,
    Sent "sent" Run,
    Delivered "delivered" Run,
    Dropped "dropped" Run,
    FirstLeaderTick "first_leader_tick" Run,
    LeaderTerms "leader_terms" Run,
    FinalTerm "final_term" Run,
    Commands "commands" Run,
    Rejected "rejected" Run,
    Accepted "accepted" Run,
    Applied "applied" Run,
    AcceptedNotApplied "accepted_not_applied" Run,
    Converged "converged" Run,
    Violations "violations" Run,
    ClientCommands "client_commands" Clients,
    ClientRequests "client_requests" Clients,
    ClientCompleted "client_completed" Clients,
    ClientExecuted "client_executed" Clients,
    ClientDuplicates "client_duplicates" Clients,
    ClientReads "client_reads" Reads,
    StaleReads "stale_reads" Reads,
    ReadTicks "read_ticks" Reads,
    Transfers "transfers" Transfers,
    TransfersCompleted "transfers_completed" Transfers,
    TransfersAborted "transfers_aborted" Transfers,
    TransferTicks "transfer_ticks" Transfers,
    SnapshotsTaken "snapshots_taken" Snapshots,
    SnapshotsSent "snapshots_sent" Snapshots,
    SnapshotsInstalled "snapshots_installed" Snapshots,
    EntriesSent "entries_sent" Snapshots,
    MaxLog "max_log" Snapshots,
    MembershipChanges "membership_changes" Membership,
    MembershipCommitted "membership_committed" Membership,
    MembershipAborted "membership_aborted" Membership,
    MembershipTicks "membership_ticks" Membership,
    ClientFinish "client_finish" Sessions,
    ReorderedWrites "reordered_writes" Sessions,
    SessionSize "session_size" Sessions,
    BusiestMessages "busiest_messages" Load,
    Registrations "registrations" Expiry,
    SessionsExpired "sessions_expired" Expiry,
    ExpiredReplies "expired_replies" Expiry,
    SessionsLive "sessions_live" Expiry,
    LeaseReads "lease_reads" Lease,
    LeaseFallbacks "lease_fallbacks" Lease,
    ProbeRounds "probe_rounds" Rounds,
    HeldWrites "held_writes" Fifo,
    LeaseOverlaps "lease_overlaps" Clocks,
    ClockSpread "clock_spread" Clocks,
    FirstLeaderRank "first_leader_rank" Clocks,
    DuplicateRegistrations "duplicate_registrations" Retention,
    SessionsEvicted "sessions_evicted" Retention,
    SessionsPeak "sessions_peak" Retention,
    SessionsLost "sessions_lost" Retention,
    KeepaliveRetries "keepalive_retries" Retention,
    RecordsSent "records_sent" Sizes,
    SnapshotRecords "snapshot_records" Sizes,
    CatchUpTicks "catch_up_ticks" Sizes,
    FarMessages "far_messages" Places,
    FirstLeader "first_leader" Places,
    MissedOwnWrites "missed_own_writes" Seen,
    BackwardReads "backward_reads" Seen,
    HeldReads "held_reads" Seen,
    Syncs "syncs" Disk,
    WritesLost "writes_lost" Disk,
    DoubleVotes "double_votes" Disk,
    SplitTerms "split_terms" Disk,
    LostCommits "lost_commits" Disk,
    Halts "halts" Disk,
}

impl Metric {
    /// The metric with this column name.
    pub fn parse(column: &str) -> Result<Metric> {
        match Metric::ALL.iter().find(|metric| metric.column() == column) {
            Some(metric) => Ok(*metric),
            None => argument(format!("Unknown metric {column}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_metric_parses_from_its_own_column_and_columns_are_distinct() {
        let mut seen = std::collections::BTreeSet::new();
        for &metric in Metric::ALL {
            assert_eq!(metric, Metric::parse(metric.column()).unwrap());
            assert!(seen.insert(metric.column()), "{} twice", metric.column());
        }
        assert_eq!(69, seen.len());
        assert_eq!(
            "Unknown metric nope",
            Metric::parse("nope").unwrap_err().to_string()
        );
    }
}

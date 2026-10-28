---
title: "Incremental Raft development roadmap"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-27
tags: [chronos]
---

# Incremental Raft development roadmap

Use the original Raft paper, especially Figure 2, as the protocol reference.
Election-only behavior must be labeled as such.

**Status (2026-10-20):**
- **R0–R3 are implemented** in v0.3 ([ADR-0008](../05-decisions/0008-timers-and-raft-elections.md),
  evidence in [EXP-0008](../06-experiments/EXP-0008-raft-elections.md)): transport,
  terms and votes with the log-freshness rule, seeded elections with split votes
  and stale-reply handling, and heartbeats with re-election after a leader crash.
- **R4–R5 are implemented** in v0.4 ([ADR-0009](../05-decisions/0009-replication-recovery-partitions.md),
  evidence in [EXP-0009](../06-experiments/EXP-0009-raft-replication.md) and
  [EXP-0002](../06-experiments/EXP-0002-majority-partition.md)):
  - replication with the consistency check, conflict-only truncation, and
    `nextIndex`/`matchIndex`;
  - the current-term commit rule with a no-op, and ordered apply;
  - crash recovery with durable term, vote, and log;
  - partitions with healing, and no minority commit.
- **R6 is partly done.** EXP-0002 is a revision-bound fault scenario with recorded
  sweeps. A reusable experiment runner and metrics are v1.0.
- Log indexes are **one-based**, with index 0 and term 0 meaning "before the first
  entry" (no sentinel entry is stored).

| Gate | Implement in order | Required evidence before moving on |
|---|---|---|
| R0 — transport | Stable nodes/IDs, deterministic delivery and timeout events | Routing, order, partition policy, repeatable trace |
| R1 — terms/votes | Follower/candidate/leader roles; durable term/vote abstraction | Term monotonicity, one vote per term, higher-term stepdown |
| R2 — elections | RequestVote, seeded timeouts, majority counting | Split votes, stale replies/timeouts, no minority winner |
| R3 — heartbeats | Empty AppendEntries and explicit timer resets | Stable leader under stated timing assumptions; reelection after loss |
| R4 — replication | Logs, prev-index/term checks, next/match indexes, commit/apply | Divergent-log repair, log matching, no conflicting applied entry |
| R5 — faults | Crash/recover durable state, partitions, heal | No minority commit, valid log reconciliation, recovery fixtures |
| R6 — experiments | Metrics and revision-bound fault scenarios | Invariant monitoring and reproducible scenario artifacts |

An early election stage without logs is an educational subsystem. Before claiming
full Raft voting correctness, include the candidate log freshness rule and regression
tests. Do not treat AppendEntries receipt as sufficient to reset every timer without
checking the protocol conditions. Use timeout generation tokens or another explicit
stale-event rule; cancellation is not assumed available from the v0.1 scheduler.

For leader commit advancement, apply the majority replication rule together with the
current-term entry restriction; do not commit old-term entries solely by counting
replicas. Persist term/vote/log before protocol actions that depend on durability.
Detailed transition tables and tests are required when each gate begins.

The first gates had fixed membership and no log compaction. Exactly-once
execution of client commands (per-client sessions, Ongaro 2014, §6.3) arrived in
v1.5 ([ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md)) for
clients that reuse a sequence number when they retry. Linearizable read-only
queries (ReadIndex, §6.4) arrived in v1.7
([ADR-0018](../05-decisions/0018-read-only-queries.md)), at the leader;
lease-based reads followed in v1.13. Leadership transfer (§3.10) arrived in v1.8
([ADR-0019](../05-decisions/0019-leadership-transfer.md)), to a named target and
without the §4.2.3 rule on real votes, which v1.10 added as an option with the
transfer's flag. Since v1.22
([ADR-0033](../05-decisions/0033-automatic-transfer-target.md)) the leader can
choose the target itself: the most caught-up member it heard from within the
minimum election timeout, chosen once. Snapshots and log compaction (chapter 5) arrived in v1.9
([ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md)): per-server
snapshots of the key-value state and the sessions, `InstallSnapshot` in one
message, no byte sizes. Since v1.23
([ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md)) messages
have sizes in records, links an optional bandwidth, snapshots may go in chunks
(Figure 5.3's `offset` and `done`, answered with LogCabin's received count), and
a leader may anchor an `AppendEntries` at its snapshot (§5.1) for a follower one
reply behind instead of sending the snapshot; each is an option, off by default.
Membership changes (chapter 4) arrived in v1.10
([ADR-0021](../05-decisions/0021-membership-changes.md)): one server at a time,
with catch-up rounds for a new server, Ongaro's 2015 rule (a leader commits an
entry of its term before appending a configuration), and the §4.2.3 vote lease
as an option. Joint consensus (§4.3) and catching a server up ahead of its
change (§4.2.1) arrived in v1.21
([ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md)) as
inputs beside the single-server ones, which stay the default. Client features arrived in v1.11
([ADR-0022](../05-decisions/0022-client-features.md)): several requests in
flight per client with an acknowledged floor in each session (§6.3), and
follower reads through a read index from the leader (§6.4). There is no FIFO
client order (§11.1.2). Session expiry arrived in v1.12
([ADR-0023](../05-decisions/0023-session-expiry.md)): clients register (Figure
6.1), leaders stamp entries with their time, sessions expire by that time as
entries apply, and keep-alives keep them (§6.3); expiry is opt-in. Lease-based
reads arrived in v1.13 ([ADR-0024](../05-decisions/0024-lease-reads.md)): a
clock per node with faults that change its rate, and an opt-in lease bound
(§6.4.1, Figure 6.3) under which a leader answers reads at once for the minimum
election timeout divided by the bound after a round a majority echoed; it
requires the vote lease or PreVote, and a transfer gives the lease up.

[Invariants](raft-invariants.md) · [System model](system-model.md) ·
[Planned election diagram](../09-diagrams/future-election-sequence.md)

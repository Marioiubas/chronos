---
title: "Incremental Raft development roadmap"
type: reference
status: planned
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Incremental Raft development roadmap

Raft is entirely deferred from v0.1. Use the original Raft paper, especially Figure 2,
as a protocol reference. Election-only behavior must be labeled as such.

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

No dynamic membership, snapshots/log compaction, linearizable read protocol, or
exactly-once client semantics are included by default.

[Invariants](raft-invariants.md) · [System model](system-model.md) ·
[Planned election diagram](../09-diagrams/future-election-sequence.md)

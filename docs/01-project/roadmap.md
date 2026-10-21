---
title: "Milestone roadmap"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-21
tags: [chronos]
---

# Milestone roadmap

Complete and review each stage before expanding scope. Versions are goals, not dates.

| Version | Deliverable | Exit evidence | State |
|---|---|---|---|
| v0.1 | Headless scheduler, build, tests, vault | Ordering/failure contract tests, repeatable demo | Complete (Java 25, 2026-10-20) |
| v0.2 | Five virtual nodes, messages, topology, fixed then seeded latency | Trace equality, message-routing/drop contracts | Complete: fixed latency (ADR-0006) and seeded jitter/loss (v0.2.1, ADR-0007), [verified](status.md) |
| v0.3 | Fixed-membership Raft elections and heartbeats | Vote/term invariants, split votes, stale timeout tests | Complete (ADR-0008, [EXP-0008](../06-experiments/EXP-0008-raft-elections.md)) |
| v0.4 | Log replication, durable-state model, crashes/recovery, partitions | Safety checks under fault scenarios; no minority commit | Complete (ADR-0009, [EXP-0009](../06-experiments/EXP-0009-raft-replication.md), [EXP-0002](../06-experiments/EXP-0002-majority-partition.md)) |
| v0.5 | Swing/AWT laboratory, inspector, timeline, controls | UI/core separation and headless parity | Complete (ADR-0010, [EXP-0010](../06-experiments/EXP-0010-laboratory.md)); the timeline is the event log plus rewind |
| v1.0 | Repeatable experiment runner, replay, charts, presentation | Revision-bound datasets and reproducible analyses | Complete (ADR-0011, [EXP-0011](../06-experiments/EXP-0011-loss-and-elections.md), [EXP-0012](../06-experiments/EXP-0012-experiment-runner.md), EXP-0002 re-run); presentation materials are drafts for the student |
| v1.1 | PreVote (chosen by the owner after v1.0) | No disruptive rejoin; safety unchanged; the cost measured | Complete (ADR-0012, [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md), [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md)) |
| v1.2 | CheckQuorum (chosen by the owner after v1.1) | A cut-off leader steps down and later commands are rejected; safety unchanged; the cost measured | Complete (ADR-0013, [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md), [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md)) |
| v1.3 | Time-series metrics (chosen with v1.2, to follow it) | Per-tick measurements that tell settling from diverged | Complete (ADR-0014, [EXP-0017](../06-experiments/EXP-0017-stale-leader-time.md), [EXP-0018](../06-experiments/EXP-0018-availability-under-loss.md)) |
| v1.4 | Cluster size and Raft timing in plans (chosen by the owner after v1.3) | Earlier datasets unchanged; PreVote's and CheckQuorum's costs measured across heartbeats and sizes | Complete ([ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md), [EXP-0019](../06-experiments/EXP-0019-timing-and-size.md)) |
| v1.5 | Client retries with deduplication (chosen with v1.4, to follow it) | A command retried after a rejection or a timeout is applied exactly once | Complete ([ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md), [EXP-0020](../06-experiments/EXP-0020-client-retries.md)) |

v0.4 was built in that order: replication without faults, then crash recovery,
then partitions. Do not use finite seeded runs to claim consensus correctness for
all executions. v0.5 kept the headless trace as the reference: the window's
runs are scripts that replay to the same trace. For v1.0, experiments must stay
revision-bound and reproducible from recorded inputs.
Membership changes, snapshots/log compaction, linearizable client reads, and true
backward time travel require separate designs and remain beyond v1.0.

**After v1.5** no milestone is committed. The other candidates, each needing
the owner's choice and its own ADR, are listed in the
[backlog](../99-claude/backlog.md).

[Raft development gates](../04-distributed-systems/raft-roadmap.md) ·
[Future UI boundary](../02-architecture/package-boundaries.md) ·
[Backlog](../99-claude/backlog.md)

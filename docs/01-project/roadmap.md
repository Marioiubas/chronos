---
title: "Milestone roadmap"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Milestone roadmap

Complete and review each stage before expanding scope. Versions are goals, not dates.

| Version | Deliverable | Exit evidence | State |
|---|---|---|---|
| v0.1 | Headless scheduler, build, tests, vault | Ordering/failure contract tests, repeatable demo | Complete (Java 25, 2026-10-20) |
| v0.2 | Five virtual nodes, messages, topology, fixed then seeded latency | Trace equality, message-routing/drop contracts | Complete: fixed latency (ADR-0006) and seeded jitter/loss (v0.2.1, ADR-0007), [verified](status.md) |
| v0.3 | Fixed-membership Raft elections and heartbeats | Vote/term invariants, split votes, stale timeout tests | Complete (ADR-0008, [EXP-0008](../06-experiments/EXP-0008-raft-elections.md)) |
| v0.4 | Log replication, durable-state model, crashes/recovery, partitions | Safety checks under fault scenarios; no minority commit | Planned |
| v0.5 | Swing/AWT laboratory, inspector, timeline, controls | UI/core separation and headless parity | Planned |
| v1.0 | Repeatable experiment runner, replay, charts, presentation | Revision-bound datasets and reproducible analyses | Planned |

Within v0.4, implement replication without faults before adding crash recovery and
partitions. Do not use election-only results to claim consensus correctness.
Membership changes, snapshots/log compaction, linearizable client reads, and true
backward time travel require separate designs and may remain beyond v1.0.

[Raft development gates](../04-distributed-systems/raft-roadmap.md) ·
[Future UI boundary](../02-architecture/package-boundaries.md) ·
[Backlog](../99-claude/backlog.md)

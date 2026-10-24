---
title: "Raft invariants and evidence boundaries"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-24
tags: [chronos]
---

# Raft invariants and evidence boundaries

They summarize target properties from the Raft paper. The **Monitored** column
says how `RaftInvariants` checks each one. Trace checks run over the typed
observations (`RaftState`, `EntryApplied`). Final-log checks run over every
member's durable log at the end of a run. Evidence:
[EXP-0008](../06-experiments/EXP-0008-raft-elections.md) (elections) and
[EXP-0009](../06-experiments/EXP-0009-raft-replication.md) (logs).

| Property | Meaning | Monitored |
|---|---|---|
| Election safety | At most one elected leader per term; votes counted by distinct member ID | Trace, since v0.3; `RaftNode` also fails on a second same-term leader |
| Leader legitimacy | A leader was observed holding a majority of votes in its term (an extra check) | Trace, since v0.3 |
| Term monotonicity | Current term never decreases through messages or recovery | Trace, since v0.3 |
| Vote discipline | A member grants at most one candidate its vote in a term, retaining it across recovery | Trace, since v0.3 (recovery tested since v0.4) |
| Leader append-only | Leader does not overwrite/remove its own log entries | By construction (only followers truncate); not separately monitored |
| Log matching | Same index+term implies matching prefix | Final logs, since v0.4 |
| Leader completeness | Committed entry is retained in leaders elected in later terms | Final logs, end-of-run form: every applied entry is on a majority and in the last leader's log |
| State-machine safety | No two nodes apply different commands at the same log index | Trace, since v0.4, across nodes and incarnations |
| Commit/apply discipline | Applied index ≤ commit index ≤ last local log index; monotonic advancement | Apply order is traced (1, 2, 3, … per incarnation); commit bounds are enforced in `RaftNode` and checked by scripted-peer tests |
| Sessions and registrations (v1.12, [ADR-0023](../05-decisions/0023-session-expiry.md); v1.19, [ADR-0030](../05-decisions/0030-sessions-continued.md)) | A request runs only in a session open for its client; every node removes the same sessions just before an index. A registration opens a session only while no session it opened is open, and is a duplicate only while one is, alike on every node; an eviction takes the least recently used open session, only just before a registration that opens one; each removal is evicted or expired by time alike on every node | Trace, per node incarnation, with a snapshot's sessions replayed from the first node's applied entries. A registration is not held to "a request runs at most once": after its session is gone a copy may open another. Not monitored: the bound itself (the trace has no configuration); `sessions_peak` measures it |
| FIFO client order (v1.17, [ADR-0028](../05-decisions/0028-fifo-client-order.md)) | A request whose entry names the client's write before it runs only after that write ran | Trace, since v1.17, per node incarnation: the write must be among those the incarnation ran, or those a snapshot it installed or restored covers. Duplicates and expired copies run nothing and are not checked. Not a full FIFO check: a write that names nobody is not checked, and `reordered_writes` measures order over first executions |

Indexes are one-based; index 0 with term 0 means "before the first entry". Empty
logs, stale replies, reordered replies, and even-sized clusters each have explicit
fixtures.

A finite test suite is evidence over tested executions, not a universal proof. A
scenario where a majority elects a leader is a liveness observation under its
assumptions. A minority's inability to commit is a safety-relevant negative test.
Two isolated nodes believing themselves leaders in different terms is not by itself
a violation of election safety.

[Original paper and Figure 2](https://raft.github.io/raft.pdf) ·
[Roadmap](raft-roadmap.md) · [Experiment methodology](../06-experiments/methodology.md)

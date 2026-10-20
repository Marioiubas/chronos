---
title: "Raft invariants and evidence boundaries"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Raft invariants and evidence boundaries

They summarize target properties from the Raft paper. **Monitored since v0.3**
(`RaftInvariants`, over `RaftState` observations): election safety, term
monotonicity, vote discipline, and **leader legitimacy**. Leader legitimacy is an
extra check: a leader must have been observed holding a majority of votes in its
term. The log properties below remain future work for v0.4. Evidence:
[EXP-0008](../06-experiments/EXP-0008-raft-elections.md).

| Property | Intended monitor / fixture |
|---|---|
| Election safety | At most one elected leader per term; votes counted by distinct member ID |
| Term monotonicity | Current term never decreases through messages or recovery |
| Vote discipline | A member grants at most one candidate its vote in a term, retaining it across recovery |
| Leader append-only | Leader does not overwrite/remove its own log entries |
| Log matching | Same index+term implies matching prefix |
| Leader completeness | Committed entry is retained in leaders elected in later terms |
| State-machine safety | No two nodes apply different commands at the same log index |
| Commit/apply discipline | Applied index ≤ commit index ≤ last local log index; monotonic advancement |

Index conventions (zero/one-based log, sentinel entry) must be selected and documented
before replication tests. Empty logs and stale replies need explicit fixtures.

A finite test suite is evidence over tested executions, not a universal proof. A
scenario where a majority elects a leader is a liveness observation under its
assumptions. A minority's inability to commit is a safety-relevant negative test.
Two isolated nodes believing themselves leaders in different terms is not by itself
a violation of election safety.

[Original paper and Figure 2](https://raft.github.io/raft.pdf) ·
[Roadmap](raft-roadmap.md) · [Experiment methodology](../06-experiments/methodology.md)

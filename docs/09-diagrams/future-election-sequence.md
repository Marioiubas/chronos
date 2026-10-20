---
title: "Planned election sequence"
type: reference
status: planned
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Planned election sequence

This is a simplified illustration, not a recorded run. Elections are implemented
since v0.3. For an observed sequence, including three simultaneous candidates and
a re-election after a crash, read the `raft` demo fixture
([raft.trace](../../src/test/fixtures/raft.trace)), analyzed in
[EXP-0008](../06-experiments/EXP-0008-raft-elections.md). The diagram omits log
freshness checks, duplicate and stale responses, higher-term transitions, and
timer tokens, all of which the tests cover.

```mermaid
sequenceDiagram
    participant S as Scheduler
    participant A as Node A
    participant B as Node B
    participant C as Node C
    S->>A: Valid election timeout
    Note over A: Increment term, persist self vote, candidate
    A->>B: RequestVote(term, lastLogIndex, lastLogTerm)
    A->>C: RequestVote(term, lastLogIndex, lastLogTerm)
    B-->>A: Vote granted if protocol permits
    Note over A: Majority includes self; become leader
    A->>B: AppendEntries heartbeat
    A->>C: AppendEntries heartbeat
```

The network adapter schedules delivery; arrows are not synchronous method calls
between node internals. See [Raft roadmap](../04-distributed-systems/raft-roadmap.md)
and [invariants](../04-distributed-systems/raft-invariants.md).

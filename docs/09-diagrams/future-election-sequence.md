---
title: "Planned election sequence"
type: reference
status: planned
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Planned election sequence

This is a simplified future illustration, not observed behavior. It omits log
freshness checks, duplicate/stale responses, higher-term transitions, timer tokens,
and failure paths that implementation tests must cover.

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

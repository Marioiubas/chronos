---
title: "Architecture and future adapter boundary"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Architecture and future adapter boundary

Solid edges show current code (v0.4). Dashed edges show proposed future dependencies.

```mermaid
flowchart TD
    App[app: ChronosApplication, Flood/Raft/Replication/PartitionScenario, RaftReport] --> Raft[consensus: RaftNode, RaftCluster, RaftInvariants]
    App --> Network[network: SimulatedNetwork, Topology, TraceEvent, faults and inputs]
    App --> Scheduler
    Raft --> Network
    Raft --> Core
    Network --> Scheduler[simulation: scheduler, SplitMix64]
    Network --> Core
    Scheduler --> Core[core: SimTime, NodeId, SimulationClock]
    UI[Future Swing/AWT laboratory] -.-> Observations[Future observation adapter over TraceEvent]
    Observations -.-> Network
```

The scheduler owns time and the network owns delivery. Nodes see only their
`NodeContext`. The UI will consume observations and enter commands at explicit
boundaries; rendering timing cannot decide simulation ordering.
`check-architecture` rejects edges that point upward.

[Package rules](../02-architecture/package-boundaries.md) ·
[Current UML](current-class-diagram.md)

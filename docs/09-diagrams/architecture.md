---
title: "Architecture and future adapter boundary"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Architecture and future adapter boundary

Solid edges show current code (v0.2). Dashed edges show proposed future dependencies.

```mermaid
flowchart TD
    App[app: ChronosApplication + FloodScenario] --> Network[network: SimulatedNetwork, Topology, TraceEvent]
    App --> Scheduler
    Network --> Scheduler[simulation: deterministic scheduler]
    Network --> Core
    Scheduler --> Core[core: SimTime, NodeId, SimulationClock]
    Scheduler --> Action[simulation: SimulationAction]
    Raft[Future consensus: Raft NodeBehavior] -.-> Network
    Raft -.-> Core
    UI[Future Swing/AWT laboratory] -.-> Observations[Future observation adapter over TraceEvent]
    Observations -.-> Network
```

The scheduler owns time and the network owns delivery. Nodes see only their
`NodeContext`. The UI will consume observations and enter commands at explicit
boundaries; rendering timing cannot decide simulation ordering.
`check-architecture` rejects edges that point upward.

[Package rules](../02-architecture/package-boundaries.md) ·
[Current UML](current-class-diagram.md)

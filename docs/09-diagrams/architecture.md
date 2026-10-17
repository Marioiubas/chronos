---
title: "Architecture and future adapter boundary"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Architecture and future adapter boundary

Solid edges show current code. Dashed edges show proposed future dependencies.

```mermaid
flowchart TD
    App[app: headless composition root] --> Scheduler[simulation: deterministic scheduler]
    Scheduler --> Core[core: SimTime + SimulationClock]
    Scheduler --> Action[simulation: SimulationAction]
    Network[Future network adapter] -.-> Scheduler
    Raft[Future Raft node state machine] -.-> Network
    Raft -.-> Core
    UI[Future Swing/AWT laboratory] -.-> Observations[Future immutable observations and commands]
    Observations -.-> Scheduler
```

The scheduler owns time. The UI consumes observations and schedules commands at
explicit boundaries; rendering timing cannot decide simulation ordering.

[Package rules](../02-architecture/package-boundaries.md) ·
[Current UML](current-class-diagram.md)

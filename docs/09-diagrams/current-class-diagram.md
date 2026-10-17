---
title: "Current v0.1 UML class diagram"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Current v0.1 UML class diagram

All types below exist in source; `ScheduledEvent` is private inside the scheduler.
Future node/Raft classes are intentionally absent.

```mermaid
classDiagram
    class SimTime {
        <<record>>
        +long ticks
        +compareTo(SimTime) int
    }
    class SimulationClock {
        <<interface>>
        +now() SimTime
    }
    class SimulationAction {
        <<interface>>
        +execute(SimulationClock) void
    }
    class DeterministicScheduler {
        -PriorityQueue events
        -SimTime now
        -long nextSequence
        -boolean advancing
        -boolean failed
        +scheduleAt(SimTime, SimulationAction) void
        +step() boolean
        +runUntilIdle(long) long
        +pendingEvents() int
        +failed() boolean
    }
    class ScheduledEvent {
        <<private record>>
        SimTime time
        long sequence
        SimulationAction action
    }
    class ChronosApplication {
        +main(String[]) void
    }
    SimulationClock <|.. DeterministicScheduler
    DeterministicScheduler *-- ScheduledEvent
    ScheduledEvent --> SimTime
    ScheduledEvent --> SimulationAction
    SimulationAction ..> SimulationClock
    ChronosApplication ..> DeterministicScheduler
```

[Domain model](../02-architecture/domain-model.md) ·
[OOP mapping](../03-java-oop/design-decisions.md)

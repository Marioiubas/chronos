---
title: "Java OOP learning objectives"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-04
tags: [chronos]
---

# Java OOP learning objectives

| Principle | Current evidence | Student explanation / exercise |
|---|---|---|
| Encapsulation | Private queue/time/failure flags in scheduler | Explain why clients cannot reorder pending events |
| Abstraction | `SimulationClock` read-only view | Explain why callbacks need time but no clock setter |
| Polymorphism | `SimulationAction` lambdas / test implementation | Replace an action without changing scheduler code |
| Interfaces | Clock and action contracts | Explain why neither needs an abstract base class |
| Composition | Scheduler owns a queue and scheduled records | Compare ownership with inheritance from a queue |
| Immutable values | `SimTime` record | Explain validation, equality, and stable ordering |
| Invariants | Constructor, enqueue, advance guards | Predict behavior for invalid time and reentrancy |
| State machines | Scheduler healthy/running/failed; `RaftNode` follower/candidate/leader (v0.3) | Trace one election by hand; name every transition and its trigger |
| Inheritance judgment | No artificial class hierarchy | Explain why changing Raft role should not change identity |
| Dependency direction | Engine has no UI dependencies; `check-architecture` | Show how a future UI can consume observations |
| Strategy pattern (v0.2) | `NodeBehavior` implementations | Swap the flood behavior for a test probe without touching the network |
| Least privilege (v0.2) | `NodeContext` capability, callback-scoped | Explain what breaks if a node could reach the scheduler |
| Sealed vs open types (v0.2) | `TraceEvent` sealed, `MessageBody` open | Explain who may extend each type and why |
| Record vs class (v0.2) | `Message`/`Link` records; `Topology` class | Explain why `Topology` is not a record |
| Inheritance judgment (v0.3) | `Role` enum field instead of role subclasses | Explain what would go wrong with `LeaderNode extends RaftNode` |
| Durable vs volatile state (v0.4) | `RaftNode` field groups and `onRecover` | Name what survives a crash, and predict a recovered node's first `RaftState` |
| Facade by composition (v0.4) | `RaftCluster` read-only views | Explain why it has no method that changes a node |
| Composition over inheritance (v0.5) | `LabPanel`, `ClusterCanvas`, `Inspector`, and since v1.26 `TimeAxisCanvas` own Swing components | Explain what a `JPanel` subclass would expose, and what `-Xlint:serial` reported |
| Model–view–controller (v0.5) | `LabSession` / `ClusterView` / `LabController` + `LabPanel` | Name which class may change the run, which only reads, and why the controller has no Swing |
| Event Dispatch Thread (v0.5) | All UI work and the session on one thread; Play is a Swing timer | Explain why no background thread is needed, and what could race if one were added |

The goal is understanding and appropriate design, not checking every OOP keyword.
An inheritance hierarchy is not required merely because this is an OOP course.
If course assessment explicitly requires inheritance, document a meaningful use
case and the tradeoff before adding it.

After each substantial change, update [design decisions](design-decisions.md), add
an explain-back exercise to the [study plan](study-plan.md), and record uncertainty.
AI-authored explanations are study material; the student must verify understanding.

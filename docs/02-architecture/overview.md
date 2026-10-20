---
title: "Architecture overview"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Architecture overview

Use one plain Java source tree with clear package boundaries. Separate modules would
add coordination cost before there is enough behavior to justify it.

The headless application composes a scheduler. `SimTime` is an immutable value;
`SimulationClock` exposes logical time without a setter. `SimulationAction` permits
interchangeable callbacks. The scheduler owns its private priority queue and failure
state. No callback runs on a separate simulation thread.

Since v0.2, `SimulatedNetwork` **owns** one scheduler (composition) together with an
immutable `Topology`, one `NodeBehavior` per node, and the trace. Nodes reach the
network only through their `NodeContext`. Deliveries are ordinary scheduler events,
so they inherit `(time, sequence)` ordering, the event budget, and the failure freeze.
The application wires scenarios (`FloodScenario`, `RaftScenario`) and prints
`TraceFormat` lines. Since v0.3, `chronos.consensus.RaftNode` is one more
`NodeBehavior`: Raft needed no change to the network's message model, only timers,
per-node randomness, observations, and crash-stop.

Dependencies point toward the core: `app → network → simulation → core`. Future
consensus logic will sit on the network contracts. Visualization will consume
immutable observations through an adapter. The engine never imports Swing/AWT, and
`check-architecture` enforces these rules mechanically. See
[package boundaries](package-boundaries.md) and the [architecture diagram](../09-diagrams/architecture.md).

## State ownership

| State | Owner | External access |
|---|---|---|
| Logical time and queue | `DeterministicScheduler` | Read time/count; schedule/advance through methods |
| Event identity/tie order | Private `ScheduledEvent` record | Not exposed |
| Membership, links, latencies | Immutable `Topology` | Sorted read-only lists and lookups |
| Message ids, trace, active node | `SimulatedNetwork` (private) | Immutable trace snapshots |
| Per-node state | Each node's own `NodeBehavior` instance | None; distinct instances enforced |
| Demo output | `ChronosApplication` / `FloodScenario` | Console only |
| Future per-node Raft state | Planned consensus behavior | Planned immutable observations |
| Future faults and randomness | Planned scenario composition | Planned explicit scenario inputs |

The scheduler is an infrastructure primitive; the network is the first simulator
layer on top of it. Lambda callbacks remain unsuitable for persisted replay. The
v0.2 trace is a typed, comparable observation stream (`chronos-trace/1`), but it is
not yet a replay log.

[Engine semantics](deterministic-engine.md) · [Domain model](domain-model.md) ·
[Testing strategy](testing-strategy.md) · [ADRs](../05-decisions/index.md)

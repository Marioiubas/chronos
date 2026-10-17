---
title: "Architecture overview"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Architecture overview

Use one plain Java source tree with clear package boundaries. Separate modules would
add coordination cost before there is enough behavior to justify it.

The headless application composes a scheduler. `SimTime` is an immutable value;
`SimulationClock` exposes logical time without a setter. `SimulationAction` permits
interchangeable callbacks. The scheduler owns its private priority queue and failure
state. No callback runs on a separate simulation thread.

Dependencies point toward the core. Future network/consensus logic uses scheduling
contracts; visualization consumes immutable observations through an adapter. The
engine never imports Swing/AWT. See [package boundaries](package-boundaries.md) and
[architecture diagram](../09-diagrams/architecture.md).

## State ownership

| State | Owner | External access |
|---|---|---|
| Logical time and queue | `DeterministicScheduler` | Read time/count; schedule/advance through methods |
| Event identity/tie order | Private `ScheduledEvent` record | Not exposed |
| Demo output | `ChronosApplication` callback | Console only |
| Future per-node Raft state | Planned consensus node/state machine | Planned immutable observations |
| Future transport/fault configuration | Planned simulation composition | Planned explicit scenario inputs |

The scheduler is an infrastructure primitive, not a whole distributed simulator.
Its lambda callbacks are intentionally unsuitable for persisted replay. Add typed
serializable domain events only when the v0.2 domain requires them.

[Engine semantics](deterministic-engine.md) · [Domain model](domain-model.md) ·
[Testing strategy](testing-strategy.md) · [ADRs](../05-decisions/index.md)

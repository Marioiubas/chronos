---
title: "Domain model and state ownership"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Domain model and state ownership

## Implemented values and contracts

| Type | Responsibility | OOP role |
|---|---|---|
| `SimTime` | Non-negative logical ticks; safe total comparison | Immutable value record |
| `SimulationClock` | Read logical time | Minimal interface and dependency boundary |
| `SimulationAction` | Execute one synchronous deterministic action | Functional interface and polymorphism |
| `DeterministicScheduler` | Enqueue, order, and advance events | Encapsulated state and composition |
| private `ScheduledEvent` | Store time, sequence, action | Internal immutable record |
| `ChronosApplication` | Wire an ordering example | Composition root |

[Current class diagram](../09-diagrams/current-class-diagram.md).

## Planned v0.2+ concepts, not classes yet

- `NodeId`: stable value identity, separate from liveness and Raft role.
- `VirtualNode`: owns behavior; does not own a real thread.
- `MessageEnvelope`: source, destination, message ID, payload, logical send time.
- `Transport`: schedules delivery using explicit topology and fault policy.
- `Scenario`: topology, initial state, seed/generator, fault schedule, stop rule.
- `Observation`: immutable trace/state data for tests and later visualization.
- `RaftNode`/state: role, term, vote, log and commit/apply positions when introduced.

Choose interfaces when substitution or isolation is needed; do not pre-create every
candidate. Raft follower/candidate/leader are changing roles of one logical node,
so a subclass hierarchy for node roles is not the default design.

Keep persistent term/vote/log distinct from volatile role/timer/commit bookkeeping.
A crash must not silently erase modeled durable state once recovery is supported.
See [system model](../04-distributed-systems/system-model.md).

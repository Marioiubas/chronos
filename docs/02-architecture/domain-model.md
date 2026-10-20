---
title: "Domain model and state ownership"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Domain model and state ownership

## Implemented values and contracts

| Type | Responsibility | OOP role |
|---|---|---|
| `SimTime` | Non-negative logical ticks; safe comparison; checked `plus` | Immutable value record |
| `NodeId` | Node identity `n1..nN`, numeric order | Immutable value record |
| `SimulationClock` | Read logical time | Minimal interface and dependency boundary |
| `SimulationAction` | Execute one synchronous deterministic action | Functional interface and polymorphism |
| `DeterministicScheduler` | Enqueue, order, and advance events | Encapsulated state and composition |
| private `ScheduledEvent` | Store time, sequence, action | Internal immutable record |
| `SplitMix64` | Seeded 64-bit stream, unbiased bounded draws, keyed derivation, draw count | Encapsulated mutable state behind a small API |
| `NetworkConditions` | Seed, max jitter, loss per mille; `FIXED` constant | Validated value record |
| `DropReason` | `NO_LINK` or `LOST`, with trace label | Enum with behavior (label) |
| `MessageBody` | Marker for immutable payload records | Open interface (extension point) |
| `Message` | Envelope: id, source, destination, send time, body | Immutable value record |
| `Link` | Directed link with fixed latency ≥ 1 | Immutable value record |
| `Topology` | Membership, links, sorted neighbors, latency lookup | Immutable class with private index |
| `NodeBehavior` | `onStart` / `onMessage` reactions of one node | Strategy interface |
| `NodeContext` | `self`, `now`, `neighbors`, `send` for one node | Capability interface |
| `SimulatedNetwork` | Owns scheduler, topology, behaviors, trace; routes messages | Composition root of the simulator |
| `TraceEvent` (`Sent`, `Delivered`, `Dropped(reason)`) | Observations | Sealed interface + records |
| `TraceFormat` | Render `chronos-trace/2` lines, header, and footer | Presentation, separate from data |
| `Observation` | Marker for typed node facts in the trace | Open interface (extension point) |
| `TraceEvent.MessageEvent` | Sealed sub-group: `Sent`, `Delivered`, `Dropped` | Nested sealed hierarchy |
| `TraceEvent.TimerFired` / `Observed` / `Crashed` | Timer, typed node fact, crash-stop | Records in the sealed set |
| `RaftNode` | One Raft server: elections and heartbeats; durable vs volatile fields | Strategy implementation; role as state |
| `Role` | Follower, candidate, leader | Enum used as state, not subclasses |
| `RaftMessage` (`RequestVote`, `VoteReply`, `AppendEntries`, `AppendReply`) | Raft RPCs as one-way messages | Sealed sub-interface of the open `MessageBody` |
| `LogEntry`, `LogPosition` | Log entry; last-entry position with the up-to-date rule | Value records with behavior |
| `RaftConfig` | Election timeout range and heartbeat interval | Validated value record |
| `RaftState` | Observed term, role, vote, leader | Value record implementing `Observation` |
| `RaftInvariants` | Checks election safety, terms, votes, legitimacy over a trace | Stateless monitor (utility) |
| `FloodScenario` | Demo topology, flood behavior, rendering | Application scenario |
| `RaftScenario` | Five-node election, leader crash, re-election, summary | Application scenario |
| `ChronosApplication` | Choose and run a demo | Entry point |

[Current class diagram](../09-diagrams/current-class-diagram.md).

## Planned v0.4+ concepts, not classes yet

- Replication state: `nextIndex`/`matchIndex`, commit index, applied state machine.
- Recovery that keeps durable fields and resets volatile ones; dynamic partitions.
- `Scenario` configuration as data (seed, fault schedule, commands, stop rule).
- Observation adapter for the Swing/AWT laboratory.

Choose interfaces when substitution or isolation is needed; do not pre-create every
candidate. Raft follower/candidate/leader are changing roles of one logical node,
so a subclass hierarchy for node roles is not the default design.

Keep persistent term/vote/log distinct from volatile role/timer/commit bookkeeping.
A crash must not silently erase modeled durable state once recovery is supported.
See [system model](../04-distributed-systems/system-model.md).

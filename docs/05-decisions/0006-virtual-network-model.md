---
title: "ADR-0006 — Fixed-latency virtual network for v0.2"
type: adr
status: accepted
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# ADR-0006 — Fixed-latency virtual network for v0.2

## Context

On 2026-10-20 the user authorized v0.2 ("start v2") after v0.1 passed its Java 25
gate. The [v0.2 proposal](../01-project/v0.2-proposal.md) listed decisions with
recommended defaults. The user did not answer them individually, so the defaults
are adopted here and can be revised by a later ADR. Constraints still hold: JDK
only, one scheduler thread, logical ticks, `(time, insertion sequence)` order, no
randomness, no wall clock.

## Decision

Build v0.2 on top of the unchanged [scheduler](0001-deterministic-event-loop.md):

1. **Values.** `NodeId` (numbered from 1, rendered `nK`) lives in `core`.
   `SimTime.plus(long)` is the only relative-time operation: the delta must be
   non-negative, and overflow throws.
2. **Messages.** `Message` is an immutable record `(id, source, destination,
   sentAt, body)`; self-addressing is rejected. `MessageBody` is an **open**
   interface, so tests and future consensus code can add payload records. Bodies
   must be immutable values whose `toString` is deterministic.
3. **Topology.** An immutable class (not a record, because it keeps a derived
   lookup index) over sorted `TreeMap`s. Links are directed, with fixed latency
   ≥ 1 tick. Iteration order is always ascending `NodeId`.
4. **Nodes.** `NodeBehavior` (strategy: `onStart`, `onMessage`) receives a
   `NodeContext` (capability: `self`, `now`, `neighbors`, `send`). The network
   creates one behavior per node from a factory, in ascending order. It rejects
   a shared behavior instance, so nodes cannot share state.
5. **Callback scope.** A context may send only while its own node's callback is
   running. A stashed context used later, or by another node, fails explicitly.
6. **Delivery.** A send gets the next message id, records `Sent`, and schedules
   delivery at `sentAt + latency`. Delivery records `Delivered`, then calls
   `onMessage`. Every send on an existing link is delivered exactly once.
   Same-tick arrivals follow send order.
7. **Missing link.** Record `Sent`, then `Dropped`; no delivery, and the run
   continues. An unknown destination, self-send, or null body is a scenario bug:
   it throws and, inside a callback, freezes the run.
8. **Observations.** `TraceEvent` is a **sealed** interface with `Sent`,
   `Delivered`, and `Dropped` records. The network keeps the list and returns
   immutable snapshots. `TraceFormat` renders schema `chronos-trace/1` lines with
   an exhaustive `switch`.
9. **Demo and checks.** The default demo is "flood once" over a fixed five-node,
   twelve-link topology. `java -jar … ordering` keeps the v0.1 demo. `verify`
   compares both against committed fixtures and adds a `check-architecture` task.
   That task forbids UI, sockets, I/O, wall time, randomness, threads, hash-ordered
   collections, and upward package imports in deterministic packages.

**Deviations from the proposal.** `Dropped` has no reason field, because v0.2 has
one drop cause and a later cause will bump the trace schema. There is no separate
`Trace` class: a list inside the network plus `TraceFormat` is enough. Behaviors
come from a factory rather than a map. Rule 5 (callback-scoped contexts) is new.

## Alternatives

- **Thread per node:** realistic-looking, but makes order depend on the OS
  scheduler; rejected by ADR-0001.
- **Separate `Transport` interface:** deferred until a second transport exists
  (for example lossy or seeded) and the substitution is real.
- **Sealed `MessageBody`:** would force every payload into the network package
  and block test and consensus payloads.
- **Latency 0:** allowed same-tick ping-pong storms and blurs causality; rejected.
- **Throwing on a missing link:** hides partitions; a recorded drop is observable.
- **Listener/observer for the trace:** useful for the v0.5 UI; snapshots are
  enough until then.

## Consequences

Five-node scenarios are reproducible traces that can be predicted by hand. Nodes
cannot reach the scheduler, other nodes, or the topology internals. There are
still no timers, crashes, loss, or random latency. Raft elections (v0.3) will
need timer events and an RNG decision, both future ADRs. Trace schema v1 is a
rerun-comparison format, not a persisted replay log.

## Validation

Acceptance tests A1–A20 in the proposal, a mutation probe (A21), `check-architecture`,
and the packaged demo fixture. Evidence is recorded in [status](../01-project/status.md)
and the v0.2 experiment records.

## Relationships

Builds on [ADR-0001](0001-deterministic-event-loop.md) and
[ADR-0004](0004-incremental-scope.md); respects [ADR-0005](0005-jdk-only-project.md).
[Domain model](../02-architecture/domain-model.md) ·
[OOP mapping](../03-java-oop/design-decisions.md)

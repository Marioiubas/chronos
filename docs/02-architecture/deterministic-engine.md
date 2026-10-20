---
title: "Deterministic event engine contract"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Deterministic event engine contract

## Time and ordering

`SimTime` stores a non-negative signed `long` tick. Ticks have no physical duration
in v0.1. Only the scheduler advances its clock, from zero to the next event's time.
An empty step leaves time unchanged. Values are compared with `Long.compare`, never
subtraction. The only relative-time operation (added in v0.2 for message latency) is
`SimTime.plus(delta)`: the delta must be non-negative, and overflow throws
`ArithmeticException` instead of wrapping.

Each enqueue assigns a strictly increasing insertion sequence. Priority is the
lexicographic pair `(event.time, event.sequence)`. Sequence increment uses checked
arithmetic; exhaustion throws before queue mutation. Priority-queue ties therefore
do not depend on heap behavior. Scheduling at the current time is valid; scheduling
in the past is rejected. An action that enqueues at its own tick goes behind
already-enqueued events for that tick.

## Execution and failure

`step()` executes at most one event and returns whether one existed.
`runUntilIdle(maxEvents)` requires a positive budget, drains no more than that many
events, and returns the count when empty. If work remains at the budget, it throws
before consuming another event. The queue is preserved and continuation is allowed.
This protects against an infinite chain of events at one tick without imposing a
physical timeout or claiming termination for arbitrary callbacks. A budget equal to
the remaining work returns normally; exactly `maxEvents` events run before the throw.

Recursive step/drain calls from an action are rejected. Scheduling from an action
is allowed. If an action throws anything — `RuntimeException`, `Error`, or a checked
exception thrown without declaration — the event is consumed, its logical time
remains current, the original failure propagates unchanged, and the scheduler is
permanently frozen for writes/advancement. Pending count/time remain inspectable.
There is no rollback of callback side effects; create a fresh scenario to retry.

Java checks `throws` clauses only at compile time. Generic rethrows, reflection, and
other JVM languages can throw a checked exception through `SimulationAction`, which
declares none. Until the 2026-10-20 audit the scheduler caught only
`RuntimeException | Error`, so such a failure escaped without freezing. It now
catches `Throwable`; Java's precise rethrow keeps the method free of `throws`
declarations. See [EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md).

## Determinism boundary

Identical ordered inputs and deterministic callbacks reproduce execution order.
This does not make arbitrary lambdas deterministic: callers must not use wall time,
ambient randomness, real I/O outcomes, concurrency races, or unordered map iteration
to decide simulation behavior. Console display is an output sink in the demo only.

v0.1 has no random component. Future random latency/loss/election timeouts need a
recorded seed, generator identity/version, stable draw order, explicit scenario
configuration, initial state, source revision, and event-schema version. A seed
alone is insufficient when code or draw order changes.

No serialization, cancellation, rewind, or bounded CPU execution of an individual
callback is implemented. The v0.2 network adds a typed observation stream on top of
the scheduler ([ADR-0006](../05-decisions/0006-virtual-network-model.md)); the
scheduler itself is unchanged. See [testing](testing-strategy.md),
[ADR-0001](../05-decisions/0001-deterministic-event-loop.md), and
[determinism experiment](../06-experiments/EXP-0001-scheduler-determinism.md).

---
title: "Deterministic event engine contract"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-10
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

**Horizon runs (v0.3).** `runUntil(horizon, budget)` executes every event with time
≤ horizon under the same budget rule. Later events stay queued, and the clock then
advances to the horizon. That is the one case where time moves without an event.
A horizon earlier than the clock is rejected. A Raft cluster with a leader never
goes idle, so horizon runs are its stop rule.

**Timers without cancellation (v0.3).** The scheduler still has no cancel
operation. Network timers carry a generation number; restarting or cancelling a
named timer makes older firings stale. A stale firing is an ordinary event that
does nothing: it uses budget but is not traced
([ADR-0008](../05-decisions/0008-timers-and-raft-elections.md)).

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

**Randomness (v0.2.1, [ADR-0007](../05-decisions/0007-seeded-variability.md)).**
The only generator is the project's own `SplitMix64`; ambient sources are banned
by `check-architecture`. Each independent consumer owns a **keyed stream**
`SplitMix64.stream(seed, domain, keys…)`: one per directed link (link domain), and
since v0.3 one per node for `NodeContext.draw`, which Raft election timeouts use
(node domain), and since v1.18 one per drifting server's clock (clock domain,
[ADR-0029](../05-decisions/0029-clocks-continued.md)): with a drift in the
conditions, `SimulatedNetwork.driftClocks` draws each named node's rate once,
in ascending node order, before the start; without drift it draws nothing.
Since v1.27 each node also has a disk stream (disk domain 4,
[ADR-0038](../05-decisions/0038-disks-and-lost-writes.md)) for
`NodeContext.drawDisk`, created at the node's first draw from it: a server with a
disk and torn writes draws once per recovery that had unsynced writes, with bound
`n + 1` for its `n` unsynced writes, and nothing else draws from it; the footer's
draw count includes it. The disk's only event source is the node timer `sync`,
ordered like every timer, so a crash scheduled before a sync started comes first
at a shared tick.
Keying makes a consumer's
draws independent of other consumers' activity and of creation order. Draw order
inside a stream is part of the documented contract: for a linked send, the loss
draw comes first, then the jitter draw. Traces record the generator identity and
seed in the header and the total draw count in the footer. A seed alone is still
insufficient: a replayable run also needs the source revision, configuration,
schema version, and initial state. Since v1.28 a run file holds them
([ADR-0039](../05-decisions/0039-replayable-runs-from-files.md)): `chronos-run/1`
as its schema, the build's revision and source digest, the cluster's setup (its
configuration and conditions with the seed), and, as the initial state, the setup
itself, since a cluster with a setup starts empty (one started from given logs has
none, and no file). With them it keeps every call the driver made on the network,
in order, and the draws by domain.

No serialization, cancellation, rewind, or bounded CPU execution of an individual
callback is implemented: callbacks stay lambdas in memory. Rewind (the
laboratory's, since v0.5, [ADR-0010](../05-decisions/0010-swing-laboratory.md)) and
run files (v1.28) work on whole runs instead, by re-execution: a fresh network
built the same way and given the same calls in the same order executes the same
events in the same `(time, sequence)` order. The calls must include the runs
between the controls: a control given at tick g for a later tick d is inserted at
g and executes before the events of d inserted after it, so the tick a control was
given, which the trace does not show, is part of the input. The v0.2 network adds a typed observation stream on top of
the scheduler ([ADR-0006](../05-decisions/0006-virtual-network-model.md)); the
scheduler itself is unchanged. See [testing](testing-strategy.md),
[ADR-0001](../05-decisions/0001-deterministic-event-loop.md), and
[determinism experiment](../06-experiments/EXP-0001-scheduler-determinism.md).

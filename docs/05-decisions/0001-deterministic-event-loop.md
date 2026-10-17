---
title: "ADR-0001 — Deterministic discrete-event loop"
type: adr
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# ADR-0001 — Deterministic discrete-event loop

## Context

Distributed failures are difficult to explain and reproduce if real node threads,
wall-clock timers, and uncontrolled interleavings choose the outcome.

## Decision

Use one single-writer event loop. Order by non-negative logical tick and monotonic
insertion sequence, reject the past, and expose step/bounded-drain operations.
Same-time callbacks may enqueue more work behind existing ties. Actions execute
synchronously. Callback failure propagates and freezes mutation because arbitrary
side effects cannot be rolled back.

## Alternatives

Thread-per-node offers familiar concurrency but makes reproducibility much harder.
Fixed-step polling is simple to animate but visits idle time and hides event order.
A full event-sourcing/replay platform adds serialization before domain events exist.

## Consequences

Headless scenarios are repeatable when inputs and actions are deterministic. This
is a model of concurrency rather than real parallel execution. Callback lambdas
cannot be persisted as replay data. A budget catches endless event generation but
cannot interrupt an individual nonterminating callback. Unordered iteration and
ambient randomness remain forbidden in future simulation policy.

## Validation

Use tie-order, nested enqueue, failure, budget, and repeat-run tests described in
[testing strategy](../02-architecture/testing-strategy.md). Actual result:
[verification](../01-project/verification.md).

[Engine contract](../02-architecture/deterministic-engine.md)

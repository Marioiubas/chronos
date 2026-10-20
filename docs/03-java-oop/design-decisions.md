---
title: "OOP design decisions mapped to code"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# OOP design decisions mapped to code

## Scheduler owns its state

The [scheduler](../../src/main/java/chronos/simulation/DeterministicScheduler.java)
composes a `PriorityQueue` rather than inheriting from it. Its public API can enforce
monotonic time, deterministic tie ordering, and failed-state behavior. Exposing the
queue would let clients bypass these invariants.

## Value record versus mutable object

[SimTime](../../src/main/java/chronos/core/SimTime.java) validates once at construction
and cannot later change its tick. Changing a queue key after insertion could invalidate
ordering, so immutable time values protect a real correctness property.

## Two small interfaces with concrete purposes

[SimulationClock](../../src/main/java/chronos/core/SimulationClock.java) lets callbacks
read time without needing a setter or understanding the queue.
[SimulationAction](../../src/main/java/chronos/simulation/SimulationAction.java) lets the
engine invoke interchangeable behaviors. It is similar to a command callback;
no serialization or undo guarantee is implied. Its dedicated name and clock input
make the contract clearer than an unqualified `Runnable`.

## Final class and private event record

Scheduler behavior depends on its guards, so subclass overriding is deliberately
unavailable. The private event record hides its identity and comparator details.
A scheduler interface is deferred until a second useful implementation or boundary
requires it; interface-per-class would add indirection without current value.

## Failure handling catches `Throwable` deliberately

Catching `Throwable` is usually a code smell, because it hides errors. Here the
scheduler catches it only to record a fact (`failed = true`) and then rethrows the
**same object**, so nothing is hidden. The invariant is "no event runs after a
half-applied callback", and it must hold however the callback failed.

Checked exceptions are a compiler rule, not a JVM rule. `SimulationAction.execute`
declares none, but a generic rethrow, reflection, or another JVM language can still
throw one at runtime. The 2026-10-20 audit showed the narrower
`RuntimeException | Error` catch let such a failure skip the freeze. Java's precise
rethrow (Java 7+) lets `throw failure` compile without `throws Throwable`: the
compiler knows the `try` block can only throw unchecked types.

## Planned role state rather than role inheritance

A future Raft node can change follower → candidate → leader during one lifetime.
Prefer explicit state and transitions, with composition if behavior grows complex.
Do not use subclass changes as a substitute for state transition semantics.

[SOLID reasoning](study-plan.md): single responsibility and dependency inversion are
useful review lenses, not reasons to create unused layers. See [ADRs](../05-decisions/index.md).

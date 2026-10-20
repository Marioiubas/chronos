---
title: "Package dependency rules"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Package dependency rules

| Package | May depend on | Must avoid | Current state |
|---|---|---|---|
| `chronos.core` | Java standard library | Simulation, network, UI, app | `SimTime`, `NodeId`, clock contract |
| `chronos.simulation` | Core + Java collections | Network, Swing/AWT, sockets, wall-clock policy | Scheduler + actions |
| `chronos.network` | Core + simulation | Consensus, visualization, app; hash-ordered iteration | Topology, messages, seeded links, timers, observations, crash and recovery, partitions, client input, trace |
| `chronos.consensus` | Core + network contracts | Visualization, app; direct scheduler access | Raft (elections, replication, recovery), `RaftCluster` wiring, invariant monitors |
| `chronos.app` | Everything below it | Algorithm implementation details | Composition root: flood, raft, replicate, partition, and ordering demos |
| `chronos.visualization` | Planned observation/control adapter | Owning consensus or transport state | Package documentation only |

**Mechanical enforcement (since v0.2).** `java tools/Chronos.java check-architecture`,
also part of `verify`, scans `core`, `simulation`, `network`, and `consensus`
sources (comments and strings removed). It fails on:
- references to a higher package (for example `chronos.app` inside `network`);
- `java.awt`, `javax.swing`, `java.net`, `java.io`, `java.nio`, `java.time`, or
  `java.util.concurrent`;
- `Random`, `SecureRandom`, `ThreadLocalRandom`, `Thread`, `currentTimeMillis`,
  `nanoTime`, `parallelStream`, or `System.in/out/err`;
- `HashMap`, `HashSet`, or `IdentityHashMap`, because their iteration order is not
  a stable simulation input.

It is a text-level heuristic, not a compiler-accurate analysis, so keep reviewing
imports. No framework dependency injection is required; constructor injection and
composition are enough.

For v0.5, UI actions enter a deterministic command queue at explicit logical
boundaries. Swing/AWT frame timing may animate observations but must never choose
message delivery order. Cross-thread snapshots must be immutable; scheduler state
remains single-writer.

[Architecture](overview.md) · [ADR-0001](../05-decisions/0001-deterministic-event-loop.md) ·
[ADR-0006](../05-decisions/0006-virtual-network-model.md) ·
[OOP rationale](../03-java-oop/design-decisions.md)

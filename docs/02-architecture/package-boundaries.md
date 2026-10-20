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
| `chronos.visualization` | Core, simulation, network, consensus | UI toolkits, `ui`, `app`; everything `network` must avoid | Headless lab session, replayable scripts, immutable read model (v0.5) |
| `chronos.ui` | Core and visualization only | Simulation, network, consensus, app; threads, I/O, wall time, randomness, hash order | Swing/AWT laboratory: controller, canvas, inspector, panel, window (v0.5) |
| `chronos.app` | Everything below it | Algorithm implementation details | Composition root: demos, and the `lab`, `script`, and `render` commands |

**Mechanical enforcement (since v0.2).** `java tools/Chronos.java check-architecture`,
also part of `verify`, scans `core`, `simulation`, `network`, `consensus`, and `visualization`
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

**UI rules (since v0.5, [ADR-0010](../05-decisions/0010-swing-laboratory.md)).**
`check-architecture` scans `ui` with its own rule set:
- Swing/AWT is allowed;
- references to `simulation`, `network`, `consensus`, or `app` are not, so the
  window can only use the read model and the controller;
- `java.io`, `java.nio`, `javax.imageio`, `java.net`, `java.time`,
  `java.util.concurrent`, `Thread`, `SwingWorker`, randomness, wall-clock reads,
  and hash-ordered collections are rejected.

Injected violations of each kind were rejected when the rules were added.

UI actions enter at explicit logical boundaries: each control applies at the
current tick and is recorded. Swing timer pacing decides only *when* the next tick
is requested, never delivery order. Everything runs on the Event Dispatch Thread,
so the scheduler keeps a single writer and no cross-thread snapshots are needed.

[Architecture](overview.md) · [ADR-0001](../05-decisions/0001-deterministic-event-loop.md) ·
[ADR-0006](../05-decisions/0006-virtual-network-model.md) ·
[OOP rationale](../03-java-oop/design-decisions.md)

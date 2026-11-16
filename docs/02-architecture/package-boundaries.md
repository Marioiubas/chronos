---
title: "Package dependency rules"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-10
tags: [chronos]
---

# Package dependency rules

| Package | May depend on | Must avoid | Current state |
|---|---|---|---|
| `chronos.core` | Java standard library | Simulation, network, UI, app | `SimTime`, `NodeId`, clock contract |
| `chronos.simulation` | Core + Java collections | Network, Swing/AWT, sockets, wall-clock policy | Scheduler + actions |
| `chronos.network` | Core + simulation | Consensus, visualization, app; hash-ordered iteration | Topology, messages, seeded links, timers, observations, crash and recovery, partitions, client input, trace |
| `chronos.consensus` | Core + network contracts | Visualization, app; direct scheduler access | Raft (elections, replication, recovery), `RaftCluster` wiring, invariant monitors |
| `chronos.experiment` | Core, simulation, network, consensus | Visualization, chart, UI toolkits, `ui`, `app`; everything `network` must avoid | Plans, the `Scenario` interface, metrics, runner, result tables (v1.0) |
| `chronos.visualization` | Core, simulation, network, consensus | UI toolkits, chart, `ui`, `app`; everything `network` must avoid | Headless lab session, replayable scripts, immutable read model (v0.5) |
| `chronos.ui` | Core and visualization only | Simulation, network, consensus, experiment, chart, app; threads, I/O, wall time, randomness, hash order | Swing/AWT laboratory: controller, canvas, inspector, panel, window (v0.5) |
| `chronos.chart` | Java standard library (AWT) only | Every other chronos package; threads, I/O (including `javax.imageio`), wall time, randomness, hash order | Bar charts drawn into an image from `ChartData` (v1.0) |
| `chronos.app` | Everything below it | Algorithm implementation details | Composition root: demos; the `lab`, `script`, `render`, `experiment`, and `report` commands; the scenario catalog and provenance; since v1.28 run files and the `record`, `replay`, and `replay-check` commands |

**Message sizes (since v1.23, [ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md)).**
A link's bandwidth needs each message's size, but `network` may not know Raft's
messages. The size is a default method of `network`'s `MessageBody`,
`payload()`, which answers 0; `consensus` overrides it in `AppendEntries` and
`InstallSnapshot`. The dependency still points from `consensus` to `network`.

**Servers in regions (since v1.24, [ADR-0035](../05-decisions/0035-servers-in-regions.md)).**
`network.Mesh` chooses link latencies from region letters; it uses only
`core`'s `NodeId` and `network`'s own `Link` and `Topology`, so no rule
changed. `experiment` (`ClusterShape.meshOr`), `visualization` (`LabSetup`),
and `app` (the scenarios) build meshes; `ui` sees none.

**What a client has seen (since v1.25, [ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md)).**
Everything new is in `consensus` (`QueryHeld`, the `seen` fields, `Reads.Before`)
or above it (`experiment`'s `seen` metric group, `app`'s `ReadBackScenario`,
`visualization`'s `LabSetup.seen`); `java.util.OptionalLong` is the only new
library type, and no rule changed.

**A time axis in the laboratory (since v1.26, [ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md)).**
`visualization.TimeAxis` reads the trace's typed notes and faults (`consensus`
and `network` types it already used) and is under the deterministic rules;
`ui.TimeAxisCanvas` sees only `TimeAxis` and `ClusterCanvas`'s colors, under
the AWT rules; `app.AxisCheck` drives `ui.LabController` headlessly, as
`LabCommands` already used `ui`. No rule changed: 105 deterministic and 12 AWT
sources.

**Run files (since v1.28, [ADR-0039](../05-decisions/0039-replayable-runs-from-files.md)).**
`network.Control` and `network.StreamDraws` use only `core` and `network` types;
`consensus.ClusterSetup` uses `network`'s `Link`, `Topology`, and
`NetworkConditions`; both packages stay under the deterministic rules (lists and
sorted maps only). The file format, its SHA-256, and every file read and write
are in `app` (`RunFile`, `RunCommands`). `ui.LabController` opens a recorded run
from a `visualization.LabScript` and saves through a `java.util.function.Function`
it is given, so `ui` still does no I/O and sees no `app` type; `ui.ToolbarLayout`,
the toolbar's layout (a correction before v1.28), implements AWT's
`LayoutManager`. No rule changed: 111 deterministic and 13 AWT sources.

**Mechanical enforcement (since v0.2).** `java tools/Chronos.java check-architecture`,
also part of `verify`, scans `core`, `simulation`, `network`, `consensus`, `experiment`,
and `visualization` sources (comments and strings removed). It fails on:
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

**Chart rules (since v1.0, [ADR-0011](../05-decisions/0011-experiment-runner.md)).**
`chart` gets the same AWT rule set, and it may reference no other chronos
package at all. `app` converts summaries into `ChartData` and writes the PNG
files. `experiment` and `ui` may not reference `chart`.

Injected violations of each kind were rejected when the rules were added (for
v1.0: 11 of 11, including `chart` importing `core`, `experiment`, `javax.imageio`,
`HashMap`, or `java.nio`; `experiment` importing `chart`, AWT, or `app`;
`System.out` in `experiment`; and `ui` importing `chart` or `experiment`).

UI actions enter at explicit logical boundaries: each control applies at the
current tick and is recorded. Swing timer pacing decides only *when* the next tick
is requested, never delivery order. Everything runs on the Event Dispatch Thread,
so the scheduler keeps a single writer and no cross-thread snapshots are needed.

[Architecture](overview.md) · [ADR-0001](../05-decisions/0001-deterministic-event-loop.md) ·
[ADR-0006](../05-decisions/0006-virtual-network-model.md) ·
[OOP rationale](../03-java-oop/design-decisions.md)

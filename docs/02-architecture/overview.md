---
title: "Architecture overview"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-10
tags: [chronos]
---

# Architecture overview

Use one plain Java source tree with clear package boundaries. Separate modules would
add coordination cost before there is enough behavior to justify it.

The headless application composes a scheduler. `SimTime` is an immutable value;
`SimulationClock` exposes logical time without a setter. `SimulationAction` permits
interchangeable callbacks. The scheduler owns its private priority queue and failure
state. No callback runs on a separate simulation thread.

Since v0.2, `SimulatedNetwork` **owns** one scheduler (composition) together with an
immutable `Topology`, one `NodeBehavior` per node, and the trace. Nodes reach the
network only through their `NodeContext`. Deliveries are ordinary scheduler events,
so they inherit `(time, sequence)` ordering, the event budget, and the failure freeze.
The application wires scenarios (`FloodScenario`, `RaftScenario`) and prints
`TraceFormat` lines. Since v0.3, `chronos.consensus.RaftNode` is one more
`NodeBehavior`: Raft needed no change to the network's message model, only timers,
per-node randomness, observations, and crash-stop. v0.4 added recovery, partitions,
and client input as scenario control on the network. `RaftCluster` wires one
`RaftNode` per member and offers read-only views. The `replicate` and `partition`
scenarios run in phases: run to a time, inspect, schedule the next input or
fault, and continue.

Dependencies point toward the core:
`app → ui → visualization → consensus → network → simulation → core`, with
`app → experiment → consensus` beside the visualization branch, and `app → chart`
on its own.
- Consensus sits on the network contracts.
- Since v0.5 the Swing window (`ui`) sees only the immutable `visualization` read
  model and a controller. The session it drives records every control as
  replayable data.
- Since v1.0 the experiment runner (`experiment`) runs plans over scenarios that
  `app` provides through the `Scenario` interface. The bar charts (`chart`) know
  only their own data records.
- Since v1.3 a `Timeline` replays each finished run's typed trace into per-tick
  series and time metrics. It adds no code to the simulation. The line charts
  are in `chart`, under the same rules as the bar charts.
- Since v1.4 a plan may name clusters (`ClusterShape`: nodes and timing).
  `Scenario` states its own cluster and the smallest one its schedule makes
  sense on, and the runner checks every pair before running. Only `app` knows
  how a demo is built on a given size. Since v1.6 a shape may also carry a link
  latency, which `app` uses to build the mesh.
- Since v1.5 a client can run on its own node (`RaftClient`, in `consensus`),
  as a `NodeBehavior` like a server. `RaftCluster.withClients` keeps it out of
  the membership. Since v1.7 clients also read, and a scenario can hand them
  operations as input; `Reads` (in `consensus`) judges every answered read for
  both the monitor and the metrics. Since v1.8 a scenario or the laboratory can
  hand a leader a transfer request as input (`TransferLeadership`); `Transfers`
  (in `consensus`) decides each transfer's outcome, again for the demo and the
  metrics alike. The network, trace, and experiment code gained no special
  case for it.
- Since v1.9 a `RaftNode` may compact its log into a `Snapshot` (in
  `consensus`), a value with the key-value state and the sessions. The cluster,
  the monitor, the timeline, and the read model learn each node's snapshot
  index, because a log then starts after it. A `ClusterShape` may carry a
  snapshot threshold, as it carries a latency.
- Since v1.10 a `RaftNode` follows a `Membership` derived from its log,
  snapshot, and bootstrap, and a leader changes it one server at a time on an
  `AddServer` or `RemoveServer` input. `RaftCluster.withSpares` builds servers
  outside the initial membership; the monitor and the timeline learn each
  server's membership from `MembershipAdopted` observations. The network and
  the trace gained no special case.
- Since v1.11 a `RaftClient` works by a `ClientPolicy` value (retry mode, read
  mode, home server, window, start, timeout). Each server's sessions are a
  `Sessions` object that keeps each client's acknowledged floor. A follower
  serves `FOLLOWER` reads with two new `RaftMessage` records, `ReadIndex` and
  `ReadIndexReply`. `LabSetup` may name clients after the servers; the read
  model gains a `ClientView` for each. The network, the trace format, and
  the experiment runner gained no special case.
- Since v1.16 a leader may batch reads (`RaftConfig.batchReads`, ADR-0027):
  `RaftNode` keeps the reads that wait for the next probe round in a third
  list beside the two it had. No message, observation, or class was added;
  `ClusterShape` keeps the flag, and `experiment` gains the optional `rounds`
  metric group.
- Since v1.17 a `ClientPolicy` may ask for FIFO client order
  ([ADR-0028](../05-decisions/0028-fifo-client-order.md)). The choice travels
  in the requests: `ClientRequest` and `RequestId` may name the write before
  them, and a leader holds a write back in a private map until it has that
  write, observing `RequestHeld`. There is no server flag; `Sessions` answers
  whether it has run a request. `LabSetup` carries the clients' choice. The
  network, the trace format, and the experiment runner gained no special case.
- Since v1.18 `NetworkConditions` may carry a clock drift
  ([ADR-0029](../05-decisions/0029-clocks-continued.md)). The network's owner
  names the clocks that drift (`SimulatedNetwork.driftClocks`): `RaftCluster`
  names its servers, never its clients. The trace gains a header field and t=0
  `CLOCK` lines only in runs with drift. A plan's conditions may name the
  drift, which the runner adds as a column after `loss`; `experiment` gains
  the optional `clocks` metric group, measured from the trace. The drift
  demo's `DriftScenario.Clock` names whose clocks its fault changes.
- Since v1.23 a message has a size
  ([ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md)):
  `MessageBody.payload()`, a default method of `network`'s interface that
  answers 0 and that `consensus` overrides for `AppendEntries` (entries) and
  `InstallSnapshot` (a snapshot's records), so `network` still knows nothing of
  Raft. `NetworkConditions` may carry a bandwidth, which delays a message by its
  records and makes no draw. A leader may send a snapshot in chunks
  (`InstallSnapshot` with an offset and a done flag, answered by a new
  `SnapshotReply`) and may anchor an `AppendEntries` at its snapshot; the
  follower keeps a partial snapshot, the leader a transfer and the highest
  index sent to each peer, all volatile. `RaftCluster.violations()` compares
  final states. A `ClusterShape` may carry a bandwidth and a chunk;
  `experiment` gains the optional `sizes` metric group. The trace gains a header
  field only in runs with a bandwidth.
- Since v1.24 servers may sit in regions
  ([ADR-0035](../05-decisions/0035-servers-in-regions.md)): `network.Mesh`, a
  value built from `core` and `network` types only, chooses each link's latency
  (near within a region, far between two) and hands `Topology` its links;
  without regions it returns `Topology.fullMesh` itself, so `SimulatedNetwork`,
  its streams, and the trace format are untouched. Every scenario builds its
  links through `RaftScenario.topology(mesh, servers, clients)`; a
  `ClusterShape`, a `LabSetup`, and a lab script may carry regions. `consensus`
  gains `ReadMode.SERIALIZABLE`, answered in one branch at the top of
  `RaftNode`'s query handler, and the predicates `linearizable()` and
  `readsAtHome()`; `experiment` gains the optional `places` metric group. No
  `ui` class changed.
- Since v1.25 a client may track what it has seen
  ([ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md)):
  `consensus` only. `ClientPolicy.seen` makes a `RaftClient` keep the highest
  index any answer gave it and send it on `ClientQuery`, `ClientRequest`, and
  keep-alives (`OptionalLong`, empty otherwise, so every earlier trace prints the
  same); the entry keeps it in `RequestId.seen`, and the success names its index
  (`ClientReply.index`). `RaftNode` holds a serializable query below it in the
  list that already held granted follower reads, and serves a local or lease
  query below it by ReadIndex, observing `QueryHeld`; `Reads` records what each
  client had seen when it sent each query (`Reads.Before`), which the monitor and
  the new `seen` metric group share. `app` gains `ReadBackScenario`; the lab's
  `LabSetup` and `LabScript` carry `seen`. No `ui` class changed.
- Since v1.26 the laboratory has a time axis
  ([ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md)), with no
  change below `visualization`. `visualization.TimeAxis` replays a lab run's
  trace (`RaftState` notes, crashes, recoveries, partitions, and a closed list
  of other notes) by ADR-0014's end-of-tick rule into spans, cuts, and marks;
  `LabSession.follow` continues a session along a recorded run, and `replay` is
  `follow` from tick 0. In `ui`, `TimeAxisCanvas` draws the axis and
  `LabController` keeps the run a click back left (`ahead`, one nullable field
  with one invariant: the session is the beginning of the recording).
  `app.AxisCheck` drives the controller headlessly for EXP-0041. The axis can
  agree with the view only because `RaftNode` notes its state (`observe`) at the
  end of its start, every timer, and every Raft message, and afresh on recovery;
  inputs, client messages, and a vote refused under the vote lease end without a
  note, and none of them changes a role or a term (ADR-0037's experiment tests
  it). A later change that steps down on an input must note it there.
- Since v1.27 a server may have a disk
  ([ADR-0038](../05-decisions/0038-disks-and-lost-writes.md)), and the disk lives
  in `consensus`, not in the network: the network knows nothing of Raft's state
  and never tells a server it crashed (ADR-0008), so a server applies its loss
  when it recovers, which is equivalent because a crashed server does nothing in
  between. `RaftNode` keeps its four durable fields and changes them at once; a
  package-private `Disk` records each change as a write and holds the image a
  crash would leave, and every sync replays the writes on the last image and
  compares the result with memory. Persisting first, every callback's context is
  wrapped in a private `Gate` that holds sends while the disk is dirty and
  releases them in order at the sync; a callback that throws runs through
  `guarded`, which halts a server answering early only on `ImpossibleState`. The
  only randomness is the disk stream, `NodeContext.drawDisk` (domain 4 in
  `SimulatedNetwork`, beside link 1, node 2, and clock 3); the only new event
  source is the node timer `sync`. `experiment` gains the `disk` metric group,
  cluster lines with a disk, and the timeline's rule after a lost write; `app`
  gains `PowerLossScenario`; the lab's setup, scripts, and axis carry the disk
  (`TimeAxis.Kind.DISK`, drawn by `TimeAxisCanvas`).
- Since v1.28 a run can be kept as a file and replayed from it
  ([ADR-0039](../05-decisions/0039-replayable-runs-from-files.md)), with no
  change to the engine's behavior. Every event stays a callback; only the
  driver's calls come from outside the simulation, so the network keeps them as
  data (`SimulatedNetwork.controls()`: `network.Control`, runs to a tick and the
  six controls, in order, with consecutive runs merged), and a cluster keeps how
  it was built (`consensus.ClusterSetup`, `RaftCluster.setup()` and
  `RaftCluster.of`). `app.RunFile` writes both, with the end, events, draws by
  stream domain (`network.StreamDraws`), and the trace or its SHA-256, as
  `chronos-run/1` text sealed by the file's SHA-256, reads it strictly, and
  replays it by re-execution; `app.RunCommands` holds `record`, `replay`,
  `replay-check`, and the laboratory's open and save, so file I/O stays in
  `app`. `LabSession` builds its cluster from `LabSetup.clusterSetup()`; in `ui`,
  `LabController.following` opens a recorded run at tick 0 with the rest ahead,
  and Save run hands the run to a saver function the window is given. What a
  replay needs is the order of the calls, runs included: a control given ahead
  of its tick sits before events of that tick queued later, which the trace's
  own lines cannot say. A driver must keep to the network's door: one that
  changed a node or a client directly would make a run its file cannot replay.
- The engine never imports Swing/AWT, and `check-architecture` enforces these
  rules mechanically. See
[package boundaries](package-boundaries.md) and the [architecture diagram](../09-diagrams/architecture.md).

## State ownership

| State | Owner | External access |
|---|---|---|
| Logical time and queue | `DeterministicScheduler` | Read time/count; schedule/advance through methods |
| Event identity/tie order | Private `ScheduledEvent` record | Not exposed |
| Membership, links, latencies | Immutable `Topology` | Sorted read-only lists and lookups |
| Message ids, trace, active node | `SimulatedNetwork` (private) | Immutable trace snapshots |
| Per-node state | Each node's own `NodeBehavior` instance | None; distinct instances enforced |
| Demo output | `ChronosApplication` and the scenarios (`RaftReport` for Raft lines) | Console only |
| Per-node Raft state (durable and volatile) | Each `RaftNode` | Copies via `state()`, `log()`, `commitIndex()`, `appliedCommands()`; typed observations in the trace |
| What a server's disk holds, its unsynced writes, and its held messages (ADR-0038) | Each `RaftNode`'s private `Disk` and outbox | `storedLog()`, `storedSnapshotIndex()`, `unsyncedWrites()`, `heldMessages()`, `halted()`; `DiskRestored` and `Halted` notes |
| Lab run, recorded actions | `LabSession` (single writer, EDT only) | `ClusterView` snapshots; `LabScript` text |
| Selection, message, play state | `LabController`, `LabPanel` | Swing widgets redrawn from the latest view |
| Faults, inputs, and randomness | Scenario control on `SimulatedNetwork`; seeded keyed streams | Traced as `CRASH`/`RECOVER`/`PARTITION`/`HEAL`/`INPUT` lines; seed in the header; since v1.28 kept as data in call order (`controls()`), with the draws by domain (`streamDraws()`) |
| How a cluster was built, a run's calls (ADR-0039) | `RaftCluster` (`ClusterSetup`, captured before the start) and `SimulatedNetwork` (`controls()`) | `RunFile`: `chronos-run/1` text with the trace or its SHA-256, sealed by the file's SHA-256 |
| Experiment plan, results | `ExperimentPlan` and `ResultTable` (immutable records); a fresh cluster per run | CSV text; the summary; chart data built in `app` |
| Provenance | The JAR manifest written by `build` | `Provenance.current()`; the first line of each result file |

The scheduler is an infrastructure primitive; the network is the first simulator
layer on top of it. Lambda callbacks remain unsuitable for persisted replay, and
they are not persisted. The trace is still an output: a typed, comparable
observation stream (`chronos-trace/4` since v0.4), not a replay log. The replayable
*inputs* are the laboratory's `chronos-lab/1` scripts (v0.5): setup, controls with
their ticks, and an end tick. They are also the `chronos-experiment/1` plans (v1.0):
scenarios, conditions, and seeds. Since v1.28 a run file (`chronos-run/1`,
ADR-0039) is the persisted replay log of one run's inputs: how the cluster was
built and every call the driver made, in order, replayed by re-execution on the
same build; what a scenario's code decided is kept as the controls it gave.

[Code map](code-map.md) · [Engine semantics](deterministic-engine.md) · [Domain model](domain-model.md) ·
[Testing strategy](testing-strategy.md) · [ADRs](../05-decisions/index.md)

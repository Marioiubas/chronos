---
title: "Domain model and state ownership"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-11-10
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
| `NetworkConditions` | Seed, max jitter, loss per mille; since v1.18 a clock drift; since v1.23 a bandwidth in records per tick and `transmissionTicks` (ADR-0034); `FIXED` constant | Validated value record |
| `DropReason` | `NO_LINK`, `LOST`, `NODE_DOWN`, or `PARTITIONED`, with trace label | Enum with behavior (label) |
| `MessageBody` | Marker for immutable payload records; since v1.23 `payload()`, the records of replicated state it carries, 0 by default (ADR-0034) | Open interface (extension point) with a default method |
| `Message` | Envelope: id, source, destination, send time, body | Immutable value record |
| `Link` | Directed link with fixed latency ≥ 1 | Immutable value record |
| `Topology` | Membership, links, sorted neighbors, latency lookup | Immutable class with private index |
| `Mesh` | Since v1.24 (ADR-0035): a full mesh's latencies, one for every link or one within a region and another between two (`regions`, one letter per named node; later nodes placed with the first ones in turn); `uniform` and `placed` factories; `topology(nodes, cycle)`, which without regions is `Topology.fullMesh` | Validated value record with two factories |
| `NodeBehavior` | `onStart`, `onMessage`, `onTimer`, `onRecover`, `onInput` reactions of one node | Strategy interface with defaults |
| `NodeContext` | `self`, `now`, `neighbors`, `send`, timers, `draw`, `observe` for one node | Capability interface |
| `SimulatedNetwork` | Owns scheduler, topology, behaviors, trace; routes messages; since v1.28 keeps its driver's calls in order (`controls()`), the events its runs processed, and the draws by domain (ADR-0039) | Composition root of the simulator |
| `Control` (`Run`, `Crash`, `Recover`, `Partition`, `Heal`, `Clock`, `Input`) | ADR-0039: one call a run's driver made on the network after the start: a run to a tick, or a control with the tick it takes effect; given at the latest run's tick | Sealed interface + records |
| `StreamDraws` | ADR-0039: a run's generator draws by stream domain (link, node, clock, disk); their total is the footer's `draws=` | Value record |
| `TraceEvent` (`Sent`, `Delivered`, `Dropped(reason)`) | Observations | Sealed interface + records |
| `TraceFormat` | Render `chronos-trace/4` lines, header, and footer | Presentation, separate from data |
| `Observation` | Marker for typed node facts in the trace | Open interface (extension point) |
| `TraceEvent.MessageEvent` | Sealed sub-group: `Sent`, `Delivered`, `Dropped` | Nested sealed hierarchy |
| `TraceEvent.TimerFired` / `Observed` / `Input` | Timer, typed node fact, client input | Records in the sealed set |
| `TraceEvent.FaultEvent` (`Crashed`, `Recovered`, `Partitioned`, `Healed`) | Scenario faults | Nested sealed sub-group |
| `RaftNode` | One Raft server: elections, heartbeats, replication, commit, apply, recovery; durable vs volatile fields | Strategy implementation; role as state |
| `Role` | Follower, candidate, leader | Enum used as state, not subclasses |
| `RaftMessage` (`RequestVote`, `VoteReply`, `AppendEntries`, `AppendReply`) | Raft RPCs as one-way messages | Sealed sub-interface of the open `MessageBody` |
| `LogEntry`, `LogPosition` | Log entry; last-entry position with the up-to-date rule | Value records with behavior |
| `RaftConfig` | Election timeout range and heartbeat interval | Validated value record |
| `RaftState` | Observed term, role, vote, leader | Value record implementing `Observation` |
| `RaftInvariants` | Election, state-machine, and apply-order checks over a trace; log matching and completeness over final logs | Stateless monitor (utility) with a private checker |
| `ClientCommand` | A client command given to a node as input | Value record implementing `MessageBody` |
| `EntryAppended`, `EntryApplied`, `CommandRejected` | Leader appended; entry applied; non-leader refused | Value records implementing `Observation` |
| `RaftCluster` | One `RaftNode` per member on one network; leader lookup, logs, combined monitor; since v1.28 `setup()` and `of(setup)` (ADR-0039) | Read-only facade (composition) |
| `ClusterSetup` (+ `Client`) | ADR-0039: how a cluster was built: nodes and links, configuration, conditions, each client's operations at the start and its policy, the spares (sorted); every other node a server | Validated value record; none for a cluster from given logs |
| `FloodScenario` | Demo topology, flood behavior, rendering | Application scenario |
| `RaftScenario` | Five-node election, leader crash, re-election, summary | Application scenario |
| `ReplicationScenario` | Commands to the leader, follower crash and recovery | Application scenario (phased script) |
| `PartitionScenario` (+ `Placement` enum) | EXP-0002: 2/3 split, commands on both sides, heal | Application scenario (phased script) |
| `RaftReport` | Shared per-node and summary lines for the Raft demos | Package-private presentation helper |
| `ChronosApplication` | Choose and run a demo or lab command | Entry point |
| `LabSetup` | Nodes, latency, Raft timing, network conditions of a lab run; since v1.24 the servers' regions and the far latency, empty letters and `far` equal to the latency without them (ADR-0035) | Validated value record |
| `LabAction` (`Crash`, `Recover`, `Partition`, `Heal`, `Command`) | One recorded control with its tick and script line | Sealed interface + records |
| `LabScript` | Setup + actions + end tick; `chronos-lab/1` format and parse | Value record with a parser |
| `LabSession` | Single-writer lab run: advance, controls at the current tick, replay, rewind, and since v1.26 follow (continue along a recorded run it begins; `replay` is `follow` from tick 0) | Controller over a `RaftCluster` (composition) |
| `TimeAxis` (+ `Span`, `Lane`, `Cut`, `Mark`, `Kind`) | ADR-0037: a lab run's history read from its trace and actions: per server, spans of ticks with one status and term at their end; the partitions; the actions; marks for a closed list of notes; queries at any tick and `chronos-axis/1` text | Immutable value record with nested records, built by a private builder |
| `ClusterView`, `NodeView` (+ `Status`), `EntryView`, `MessageView` | Immutable snapshot for the window | View-model records |
| `LabController` | Selection, message, enablement, and the only path from buttons to the session; since v1.26 `goTo` (a click on the time axis) and the recording ahead a click back keeps; since v1.28 `following` (a recorded run at tick 0 with the rest ahead) and Save run through a saver function it is given (ADR-0039) | Plain class in `ui`, no Swing, no file I/O |
| `ClusterCanvas`, `Inspector`, `LabPanel`, `LabWindow` | Draw the view, show a node's log, the whole window, the frame (clamped to the screen since v1.26) | Classes that own Swing components |
| `ToolbarLayout` | The toolbar's layout: a left-aligned row like `FlowLayout`'s, wrapped where it wraps, with a preferred height that counts the rows, so a longer clock label adds a shown row instead of hiding the last button (a correction before v1.28) | Package-private class implementing `java.awt.LayoutManager`; extends nothing |
| `TimeAxisCanvas` | ADR-0037: draws a `TimeAxis` under the cluster canvas (lanes, cuts, actions, marks, the current tick, the recording faded), zooms, and turns a click into a tick | Class that owns its Swing component (an anonymous one, as `ClusterCanvas`); the panel puts it in a scroll pane capped at ten lanes |
| `RunFile` (+ `Replayed`) | ADR-0039: one finished run as `chronos-run/1` text: name, build, setup (a lab header or the generic lines), the calls, end, events, draws, the trace or its SHA-256, the file's SHA-256; strict reading with a line number on every refusal; replay by re-execution, the replay at the controls' own ticks, and the laboratory's script of a lab run | Package-private value record in `app` with a private reader class |
| `RunCommands` (+ `Executed`, `Outcome`, `Checked`, `Trace`) | ADR-0039: `record`, `replay`, `replay-check` (EXP-0043's measures), and the laboratory's open and save; file I/O | Package-private application helper |
| `AxisCheck` | ADR-0037: `axis-check PLAN [DIR]`: the axis against the view at every tick, the jump against the steps, and the way back through `LabController` (EXP-0041) | Package-private application helper |
| `LabCommands` | `lab`, `script`, `render` on the command line; file and image I/O | Application helper |
| `Sessions` (+ `Registration`), `RegisteredSession` | A server's client sessions, implicit and registered (ADR-0023); a registered session's client, the number its registration carried, its numbers and floor, its last activity, and the index of its latest applied entry (ADR-0030); `register` says whether a registration opened a session or used the one its copy opened, and whom it evicted | Package-private state-machine class returning a record; immutable value record for snapshots |
| `SessionExpired` | A registered session removed just before an index: expired by the log's time (ADR-0023), or `evicted` as the least recently used under `RaftConfig.maxSessions` (ADR-0030) | Value record implementing `Observation` |
| `RaftMessage.SnapshotReply` | ADR-0034: a follower's answer to a chunk that did not complete a snapshot: the snapshot's index and how many of its records it holds | Value record in the sealed `RaftMessage` set |
| `RaftMessage.InstallSnapshot` (offset, done) | ADR-0020's snapshot message; since ADR-0034 also a chunk: the records from `offset`, `done` on the last; prints as before when whole | Value record with a second constructor |
| `Snapshot.records()`, `slice`, `append` | ADR-0034: a snapshot's records (keys, clients, registered sessions; the header is not one), a part of them, and two parts joined; `append` refuses another header or a record already held | Behavior on an immutable value record |
| private `RaftNode.ChunkedTransfer`; `partialSnapshot`, `sentIndex`, `heldRecords` | ADR-0034: a leader's transfer to a peer (a snapshot and an offset), the part a follower holds, the highest index a leader sent each peer, and each peer's most records held since its match index grew; all volatile | Private record and fields in the server that owns them |
| `ClientPolicy.seen`; `ClientQuery.seen`, `ClientRequest.seen`, `RequestId.seen` | ADR-0036: whether a client tracks the highest log index it has seen, and the index it sent with a query, a request, or a copy of one (`OptionalLong`, empty for a client that does not track; printed only when present); `RequestId.identity()` drops it | Value-record components with custom `toString`s |
| `ClientReply.index` | ADR-0036: the log index of the entry whose application a success answers, for a request that carried `seen`; 0 otherwise | Value-record component |
| `QueryHeld` | ADR-0036: a server did not answer a query at once because it had applied less than its client had seen (a serializable query held, a local or lease query served by ReadIndex) | Value record implementing `Observation` |
| `Reads.Before` | ADR-0036: what a client had seen when it sent a query (its highest acknowledged own write's first execution, its highest answer, whether the query was tracked), kept per client and sequence number by `Reads` | Value record |
| `RaftNode.AppliedState` | ADR-0034: a server's state machine (keys, sessions and floors, registered sessions, commands executed), compared by the final-state check | Public value record |
| `Disk` (+ `Write`: `TermAndVote`, `Append`, `Truncate`, `Install`; `Image`) | ADR-0038: a server's stable storage: the image a crash would leave (term, vote, snapshot, log), the writes not yet synced in the order made, a sync that replays them and fails on a change made without a write, and a restore that keeps a prefix | Package-private class owned by one `RaftNode`; a sealed interface of records; an immutable image |
| private `RaftNode.Gate`, `HeldMessage`; `outbox`, `halted` | ADR-0038: the context that holds a server's sends while its disk has unsynced writes (persisting first), what it held in order, and whether a server answering early halted | Private decorator of `NodeContext`, record, and fields; the outbox is volatile, cleared at recovery |
| `RaftNode.ImpossibleState` | ADR-0038: a state Raft rules out, met at one of two checks ("Two leaders in term", "Refusing to truncate committed entry"); the only failure that halts a server answering early | Package-private unchecked exception (an `IllegalStateException`) |
| `DiskRestored`, `Halted` | ADR-0038: a recovery from what the disk kept (kept and lost writes, term, vote, last index); a server answering early that halted, with the check's message | Value records implementing `Observation` |
| `PowerLossScenario` (+ `Variant`) | ADR-0038: every server loses power one tick after the third write is applied (`WRITES`) or the first leader is observed (`ELECTION`), and gets it back 20 ticks later | Application scenario (phased script) |

[Current class diagram](../09-diagrams/current-class-diagram.md).

## Planned v1.0 concepts, not classes yet

- An experiment runner that sweeps scripts or scenarios over seeds and conditions
  and writes revision-bound result tables (today EXP-0002's sweep is a shell loop).
- Scenario configuration as data for the code-written demos (`replicate`,
  `partition`), building on `LabScript`.
- Charts of experiment results, drawn with Java2D.

Choose interfaces when substitution or isolation is needed; do not pre-create every
candidate. Raft follower/candidate/leader are changing roles of one logical node,
so a subclass hierarchy for node roles is not the default design.

Keep persistent term/vote/log distinct from volatile role/timer/commit bookkeeping.
A crash must not silently erase modeled durable state once recovery is supported.
Since v1.27 (ADR-0038) the persistent fields have two forms when a server has a
disk: the fields in memory, changed at once, and the `Disk`'s image, which holds
only what a sync made durable; a crash keeps the image (or the image and a drawn
prefix of the unsynced writes), never the fields. Without a disk the fields are
the image, as before.
See [system model](../04-distributed-systems/system-model.md).

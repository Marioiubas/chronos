---
title: "ADR-0010 — Swing/AWT laboratory with recorded, replayable sessions (v0.5)"
type: adr
status: accepted
created: 2026-10-20
updated: 2026-11-04
tags: [chronos]
---

# ADR-0010 — Swing/AWT laboratory with recorded, replayable sessions (v0.5)

## Context

The v0.5 row of the [roadmap](../01-project/roadmap.md) asks for "a Swing/AWT
laboratory, inspector, timeline, controls" with the exit evidence "UI/core
separation and headless parity". Earlier decisions constrain it:
- JDK only, so Swing/AWT and no JavaFX ([ADR-0005](0005-jdk-only-project.md));
- one deterministic event loop ([ADR-0001](0001-deterministic-event-loop.md));
- the boundary already written in [package boundaries](../02-architecture/package-boundaries.md):
  UI actions enter at explicit logical boundaries; frame timing never chooses
  delivery order; snapshots are immutable; the scheduler has a single writer.

A user who presses buttons at arbitrary wall-clock moments must still produce a
run that can be repeated exactly, headlessly, and explained from its trace.

## Decision

### Packages

1. **`chronos.visualization`: headless and deterministic.** It holds the lab
   session controller, the action script, and an immutable read model. It may use
   `core`, `simulation`, `network`, and `consensus`. It must not use UI toolkits
   or reference `ui` or `app`. It joins the `check-architecture` deterministic
   packages.
2. **`chronos.ui`: Swing/AWT only.**
   - It may reference `chronos.core` and `chronos.visualization`, never
     `simulation`, `network`, `consensus`, or `app`. So the UI can only see the
     read model and call the session.
   - It must not use threads, `java.util.concurrent`, randomness, wall-clock
     APIs, file or network I/O, or hash-ordered collections.
   - `javax.swing.Timer` is the only pacing source.
   - `check-architecture` gains this second rule set.
3. **`chronos.app`** wires the command line: `lab`, `script`, and `render`
   (below). It keeps file and image I/O out of the UI.

### Session semantics

4. **Single writer.** `LabSession` owns one `RaftCluster` and is not thread-safe.
   The UI calls it only on the Event Dispatch Thread (EDT). There are no
   background threads, and every call is synchronous and bounded by an event
   budget.
5. **Time moves only by explicit advances**: step N ticks, or run to a tick. In
   *Play*, a `javax.swing.Timer` on the EDT advances exactly one tick per firing.
   Wall-clock time decides only *when* the next advance call happens, never what
   happens within a tick.
6. **Controls apply at the current tick.** The controls are crash, recover,
   partition, heal, and a client command to a chosen node. Each is scheduled on
   the network at `now` and applied at once (`runUntil(now)`), after every event
   already processed at that tick.
   - An invalid control (crash a down node, heal without a partition, and so on)
     fails explicitly.
   - "Send to leader" resolves the leader at that moment and records the
     concrete node.
7. **Recording.** Every applied control becomes an immutable `LabAction` (sealed:
   `Crash`, `Recover`, `Partition`, `Heal`, `Command`) with its tick. The cluster
   setup, the actions, and an end tick form a `LabScript`: the complete input of
   the run.
8. **Script format `chronos-lab/1`**, one line each, ticks non-decreasing:

   ```text
   # chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0
   t=40 command n1 x=1
   t=50 partition n1,n2
   t=120 heal
   t=200 end
   ```

9. **Headless parity.** Replaying a script performs the same network calls in the
   same order as the interactive session: advance to each action's tick, apply
   it, and finally advance to the end tick. The trace is therefore identical.
   Stepping one tick at a time or in one jump makes no difference, because
   `runUntil` only drains the same ordered queue.
10. **Rewind is re-execution.** Rewinding to tick T builds a fresh session and
    replays the actions with tick ≤ T, then advances to T. Later actions are
    discarded (a new branch). This is reproducible rerun, not state restoration.

### Read model and window

11. **`ClusterView`** is an immutable snapshot built after each change from the
    cluster and its trace. It has:
    - the tick and the current leader;
    - per node: status (leader, candidate, follower, or down; a view concept that
      merges role and crash state), term, vote, known leader, log entries
      marked committed or not, commit index, and applied count;
    - the partition side;
    - the in-flight messages: sent and not yet delivered or dropped, with
      progress = elapsed ticks / link latency, clamped to [0, 1]. Jitter can make
      a message arrive later than the bar suggests;
    - the most recent trace lines.

    The UI keeps only views, never simulation objects.
12. **One window.** `LabPanel` holds:
    - a cluster canvas: nodes on a circle colored by status, moving message
      dots, and the partition cut;
    - an inspector for the selected node, with its log;
    - the event log and the current script;
    - a toolbar.

    `LabPanel` does not depend on `JFrame`. It can therefore be built, laid out,
    and painted headlessly for tests and for `render`. `LabWindow` only puts it
    in a frame when a display exists.
13. **Command line.**
    - `lab [seed=N] [jitter=T] [loss=P]` opens the window. Without a display it
      exits 2 and points to `render` and `script`.
    - `script FILE` replays a script and prints the schema-4 trace plus the Raft
      report.
    - `render FILE PNG` replays a script and writes a picture of `LabPanel` at
      its end.

## Alternatives

- **Simulation on a background thread, UI polling snapshots.** This is closer to a
  "live" system, but it introduces races, locks, and cross-thread visibility for
  no benefit: a five-node step takes microseconds. Rejected.
- **A viewer for finished traces only.** It is deterministic for free, but it is
  a player, not a laboratory: no faults or commands can be injected. Its strength
  is kept through scripts and rewind.
- **Controls scheduled at arbitrary future ticks.** This would be more flexible
  (the `partition` demo schedules its heal in advance), but the recorded run would
  then depend on *when* the user typed it, not only on the tick it names. Applying
  at the current tick keeps the script and the user's experience the same.
- **Save snapshots for rewind.** It would be faster, but every protocol object
  would need deep copying, which is a new source of bugs. Re-execution reuses the
  determinism already verified. Deferred until runs are long.
- **JavaFX or a web UI:** excluded by ADR-0005.

## Consequences

- A new `ui` package, with its own mechanical rules. Existing demo traces are
  unchanged.
- Scripts are the first replay format; v1.0's experiment runner can build on
  them.
- Limits:
  - The lab covers Raft clusters on a full mesh (no flood demo, no custom
    topologies).
  - The circle layout suits about 3–9 nodes.
  - Message progress is approximate under jitter.
  - Rewind cost grows with the run length.
  - A real-screen check is a manual step: Xvfb, a virtual display, is used in the
    cloud session.

## Validation

- **Script:** parse/format round trip; rejected malformed lines with line numbers.
- **Session:** control validation; the trace of an interactive-style session
  equals the trace of replaying its script; rewind followed by the same steps
  reproduces the same trace prefix.
- **Read model:** statuses, commit marks, partition side, and in-flight messages
  against hand-built runs.
- **UI, headless:**
  - controller methods change the session and refresh the views;
  - the canvas paints each status color at the node centers;
  - hit-testing selects nodes;
  - the inspector shows the selected log.
- **Packaged:** `script` on a fixture script matches a fixture trace twice, as
  part of `verify`.
- **Manual walkthrough:** the real window under Xvfb, driven through its buttons,
  with screenshots, recorded in an experiment.
- **A mutation probe** over the new packages.

## Relationships

Builds on [ADR-0009](0009-replication-recovery-partitions.md),
[ADR-0005](0005-jdk-only-project.md), and [ADR-0001](0001-deterministic-event-loop.md).
[Package boundaries](../02-architecture/package-boundaries.md) ·
[Roadmap](../01-project/roadmap.md)

Extended (2026-11-04) by [ADR-0037](0037-time-axis-in-the-laboratory.md): a click
on the laboratory's time axis re-executes the run the same way as item 10, but
keeps the run it left as a recording ahead; Rewind 10 keeps item 10's meaning.

## Implementation notes (2026-10-20)

The decision stands. Details the code (`8109744`, `b11c056`, `71fedc7`) adds:

- **Composition, not Swing inheritance.** `ClusterCanvas`, `Inspector`, and
  `LabPanel` are plain classes that *own* their Swing components. Only an
  anonymous `JComponent` overrides `paintComponent`.
  - With `-Xlint:all -Werror`, a `JPanel` subclass with ordinary fields fails
    the `[serial]` lint: Swing components are `Serializable`. A probe compile
    showed this before the UI was written.
  - Composition also keeps the classes small and their state ordinary.
- **`LabController`** lives in `ui` but imports no Swing. It holds the selection,
  the latest view, and a one-line message, so all button logic is testable
  without a display. A refused control becomes the message instead of an
  exception on the Event Dispatch Thread.
- **`render`** selects the current leader before painting, so the picture
  includes a log in the inspector.
- **Manual walkthrough.** [`tools/LabWalkthrough.java`](../../tools/LabWalkthrough.java)
  drives the real window with `java.awt.Robot` on any display (Xvfb in the cloud
  session). It exits non-zero unless the recorded script replays headlessly to
  the same view.

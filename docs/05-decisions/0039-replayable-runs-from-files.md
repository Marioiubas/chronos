---
title: "ADR-0039 — Replayable runs from files (v1.28)"
type: adr
status: accepted
created: 2026-11-10
updated: 2026-11-10
tags: [chronos]
---

# ADR-0039 — Replayable runs from files (v1.28)

## Context

The last of the eleven milestones the owner chose after v1.17 ("okay go ahead with candidates 1-11 in order"):
"replayable runs from files: an event schema for persisted runs". The open question it answers: "What event schema enables
replay?", with the default "Lambdas remain in-memory only".

What already holds:
- **A seed is not a replay key.** [ADR-0007](0007-seeded-variability.md): "A seed alone is not a replay key: it must be
  paired with the source revision, configuration, generator identity, and schema. The header and footer carry most of
  this." The engine contract: "A seed alone is still insufficient: a replayable run also needs the source revision,
  configuration, schema version, and initial state."
- **The trace is an output.** [ADR-0006](0006-virtual-network-model.md): "Trace schema v1 is a rerun-comparison
  format, not a persisted replay log." The architecture overview: "Lambda callbacks remain unsuitable for persisted
  replay. The trace is a typed, comparable observation stream (`chronos-trace/4` since v0.4), not a replay log."
- **Two input formats exist, each for one kind of run.** A lab script is "the complete input of the run"
  ([ADR-0010](0010-swing-laboratory.md), item 7): setup, actions at their ticks, end. A plan names scenarios, conditions,
  and seeds ([ADR-0011](0011-experiment-runner.md)); a demo scenario is a lambda in the catalog (ADR-0011,
  implementation notes: "Each demo and each `script:PATH` is one lambda, not a class"), and its schedule is code that
  reads the run as it goes (`RaftScenario.run`: "Runs to `CRASH_AT`, crashes whichever node then leads, and continues to
  `HORIZON`").
- **Every external influence passes through one door.** Scenario control (`scheduleCrash`, `scheduleRecover`,
  `schedulePartition`, `scheduleHeal`, `scheduleClockRate`, `scheduleInput`) and `runUntil` are calls on
  `SimulatedNetwork` from outside every node callback ([ADR-0008](0008-timers-and-raft-elections.md), items 5-6;
  [ADR-0009](0009-replication-recovery-partitions.md), items 1-3); the scheduler orders events "by non-negative logical
  tick and monotonic insertion sequence" ([ADR-0001](0001-deterministic-event-loop.md)), and randomness comes only from
  keyed `splitmix64` streams (ADR-0007).

The dissertation states the principle a run file applies, for state machines: "Each log contains the same commands in the
same order, so each state machine processes the same sequence of commands. Since the state machines are deterministic,
each computes the same state and the same sequence of outputs." (Ongaro 2014, §2.1, pp. 5-6). And it says how a
nondeterministic decision becomes replayable: "the server receiving a client request can augment that request with
additional nondeterministic inputs, such as its current time and a random number, before appending the request into the
replicated logs. All of the servers' state machines can then process the augmented request deterministically." (§11.6, p.
162). A Chronos run is a deterministic machine of its setup and its inputs; a scenario's decisions are the
"nondeterministic inputs" in that sense (made by code from the run's state); a run file is the log that holds their
results.

## Decision

### What a run is, as data

1. **The network keeps its driver's calls (`network.Control`, sealed).** `SimulatedNetwork.controls()` lists, in order,
   every call made on it after the start from outside every node callback: `Run(at)`, a run of every event up to tick
   `at` (`runUntil`; `runUntilIdle` is recorded as a run to the tick it ends at), and the six controls `Crash`, `Recover`,
   `Partition`, `Heal`, `Clock`, and `Input(at, node, body)`. A control is *given* at the tick of the latest run (tick 0
   before any) and takes effect at its own tick, never earlier. **Two runs in a row merge** into one to the later tick:
   with nothing given between them they process the same events in the same order. A control the scheduler refuses is not
   recorded, and a run refused for its arguments (a horizon in the past, a budget below one) is neither recorded nor
   counted. Once a run has thrown (a callback failed, the event budget ran out) or a control was given before the start,
   `controls()` refuses: no list of calls can put a network back inside a tick. What a replay needs is the **order of
   the calls, runs included**; the tick each control was given follows from that order. `SimulatedNetwork.events()`
   counts the events its runs processed; `streamDraws()` gives the draws by stream domain (link, ADR-0007; node,
   ADR-0008; clock, [ADR-0029](0029-clocks-continued.md); disk, [ADR-0038](0038-disks-and-lost-writes.md)), whose total
   is the footer's `draws=`. Nothing else in the network changes.
2. **A cluster keeps how it was built (`consensus.ClusterSetup`).** A record of the nodes and links, the configuration,
   the conditions, each client's operations at the start and its policy, and the spares; every other node is a server.
   `RaftCluster` captures it in its constructor (before the start, so a client's operations are its initial ones) and
   gives it back with `setup()`; `RaftCluster.of(setup)` builds the same cluster again. A cluster started from given logs
   (a test-only constructor) has no setup: its initial state is not data here. `LabSetup.clusterSetup()` is the lab's, and
   `LabSession` builds its cluster from it, so the laboratory and a replay build one way.
3. **What is data and what stays a callback.** Every event in the scheduler stays a callback: a node's start, a delivery
   (of a `Message` record), a timer firing (node, name, generation), and each control (a closure over its arguments).
   Only the controls come from outside the simulation; the rest follows from them, the setup, and the seeded streams, by
   deterministic code. A scenario's lambdas and phased schedules are not persisted; what they gave the network is, as the
   controls it recorded. Message bodies and notes are records with deterministic text, and only the seven input bodies
   (`ClientCommand`, `TransferLeadership`, `AutoTransfer`, `AddServer`, `RemoveServer`, `JointChange`, `CatchUp`) need to be
   read back.

### The file

4. **`chronos-run/1`**, text, one line per item, in this order, each line once unless marked:
   ```text
   # chronos-run/1
   name NAME                                 (the trace header's scenario name; one line of text)
   provenance revision=R source=D java=V     (the JAR manifest's commit and source digest; unknown outside a JAR)
   setup lab # chronos-lab/1 ...             (a lab run: its lab header, read by LabScript's own parser)
   | setup cluster
     links NODE L,L,-,...                    (one per node, in order: the latency to each node, - for none or itself)
     spares NODES                            (optional)
     client NODE mode=M reads=R [home=N] window=W start=S timeout=T [keepalive=K after=A [retried=on]] [fifo=on] [seen=on]
     operation NODE TEXT                     (any number, in order, after their client's line)
     config timeout=MIN-MAX heartbeat=H [prevote=on] [checkquorum=on] [leasevote=on] [snapshot=N] [chunk=C] [expiry=T]
            [maxsessions=N] [lease=B] [batchreads=on] [anchor=on] [disk=D] [persist=later] [torn=on]
     conditions rng=splitmix64 seed=S jitter=J loss=L [drift=D] [bandwidth=B]
   run t=T                                   (any number of calls, in order)
   t=T crash|recover NODE | t=T partition NODES | t=T heal | t=T clock NODE RATE | t=T command NODE TEXT
   t=T transfer NODE TARGET|auto | t=T add|remove NODE SERVER | t=T joint NODE NODES | t=T catch-up NODE SERVER
   end t=E events=N                          (E is the last run's tick)
   draws link=A node=B clock=C disk=D
   trace lines=N sha256=HEX                  (followed by the N trace lines: header, one per event, footer)
   | digest lines=N sha256=HEX               (the trace left out)
   sha256 HEX                                (of every line above)
   ```
   The control words are the lab script's where it has them; `joint` and `catch-up` are the two inputs the laboratory has
   no control for. The configuration's keys and values are the lab header's. The streams are named by the generator, the
   seed, and their domains (item 1), and `draws` counts each domain's draws. The trace is `chronos-trace/4` exactly as
   `script FILE` prints it, its footer counting the network's own events; its SHA-256 is that of the trace lines with a
   line break after each, in UTF-8: what `sha256sum` computes for them.
5. **Strict reading.** The last line's SHA-256 is checked first; a file changed after it was written is refused before
   anything in it is read. Line endings may be `\r\n`. Then every line is read in its one place: a field unknown,
   repeated, or out of its written form (a number as Java writes it, an option that is off written as nothing, a lab
   header, a setup, or a control written otherwise than this build writes it) is refused with its line number;
   `# chronos-run/2` is refused as "this build reads chronos-run/1"; `rng=` other than `splitmix64` is refused. A file
   that reads but could not run is refused too, with its line: a control on a node the setup does not have, a partition
   that leaves no node on the other side, and a setup that does not build a cluster (no member left, a client's home that
   is not a server). A refusal is explicit, never a guess. **The SHA-256 is not a signature:** it refuses an accidental
   change; a deliberate one can be resealed (`sha256sum`), and is then refused by strict reading where it breaks the
   written form, or shown by the replay as a mismatch; an edit that changes nothing the run does (a recovery of a
   server that is up, two controls of one tick that commute, a control for a tick past the end) replays to a match,
   since the replay compares what the run did, not the file's text.
6. **Stability.** A later optional field (a configuration option, a policy field) is written only where it is used, so
   files that do not use it keep their meaning and their exact text; an older build refuses a file that uses it (unknown
   field). A later control or input kind gets a line (`Control` is sealed, so a new kind does not compile without one, and
   writing an input with no line fails before anything is written). A new note needs nothing: the trace carries its text.
   A changed meaning of an existing line is a new schema, `chronos-run/2`.

### Writing and replaying

7. **Writing.** `record SCRIPT FILE.run` (the script's own run; name `lab-script` with the configuration's suffixes, as
   `script` names it) writes the trace; `record PLAN DIR [scenario=NAME] [seed=N]` (each run of a plan, or those chosen,
   as `NAME-NNNNN.run` numbered in plan order; a demo's run is the plan's run of its catalog name, a lab script's run
   carries its lab header) writes digest files. `trace=digest` or `trace=full` chooses the other form. A plan's run
   files with their traces averaged about 200 KB each in development (98 730 runs would be about 20 GB); a digest file is
   about a kilobyte plus 8 bytes a call. A run of 100 000 ticks at the development rate (about 4.9 trace lines a tick,
   108 bytes a line) writes about 53 MB with its trace. The laboratory: `lab ... out=FILE` enables **Save run** (in the
   inspector), which writes the run the window holds, with its trace: the recording ahead if a click back left one (the
   session begins it), else the session's run so far.
8. **Replaying.** `replay FILE.run` builds the cluster from the setup, makes the calls in order, and prints the run as
   `script` does (trace, footer, every server's final state) and `# replay` with the comparison: `match`, the first trace
   line that differs (or, with a digest alone, the two digests and line counts), the end, events, or draws that differ,
   or where the replay stopped. Each run of a replay may process at most the recorded number of events, so a replay that
   diverges into more work stops. `replay DIR` replays every `.run` file in a directory, one line each and a total. Exit
   0 for matches, 1 for a mismatch, 2 for a file refused before anything ran.
9. **In the laboratory.** `lab FILE.run [out=FILE]` opens a run the laboratory wrote (a lab header, every control given at
   its own tick and run at once) after checking that its script's replay gives the recorded trace; the window starts at
   tick 0 (the actions at tick 0 applied, as a click back to 0 applies them) with the rest of the run as the recording ahead
   ([ADR-0037](0037-time-axis-in-the-laboratory.md)): Step, Play, and clicks follow it; a control branches. Another run
   file is refused with the reason.
10. **What a replay compares.** The trace's SHA-256, which covers every line and the footer (the end, the events, the
    total draws, and the counts of every kind); the first differing line when the lines are there; and the file's own
    `end`, `events`, and per-domain `draws` against the replayed network's. The build is compared and reported, never a
    reason to refuse: equality is promised on the build that wrote the file; on another build, a match says the change did
    not alter this run and a mismatch that it did.
11. **`replay-check PLAN [DIR]`** runs every run of a plan, writes its file in memory, reads it back, replays it, and
    measures: the match, the replayed run's metrics against the executed run's, the replay with every control given at
    its own tick after a run there, in tick order (the trace's own fault and input lines, applied as the laboratory
    applies an action), the controls given ahead (below), the laboratory's replay for a lab script, and eight one-byte
    corruptions; with `DIR`, `NAME-replay.csv`, `NAME-replay-summary.csv` (per group, with the runs that gave a control
    ahead and those that did not, and how many of each replay differently at their ticks), and `NAME-replayed-runs.csv`
    (the run table of the replayed runs, as `experiment` writes the plan's). EXP-0043 registers it.

    **When the given tick matters.** A control given at tick g for tick d runs, at d, after the events of d queued before
    it and before those queued after it; given at d after a run to d, it runs after all of them. A callback never queues
    an event at its own tick (links and timers are at least one tick, and a re-timed timer falls after the current tick),
    so every event of d is queued by the end of tick d − 1, but not necessarily before the control: the controls still to
    run at d − 1 when it was given, those for d − 1 given in the same gap of calls or a later one at d − 1 (and, before
    any run, the nodes' starts at tick 0), can queue events for d after it. So the replay at the controls' own ticks
    equals the run when no control is given two or more ticks ahead, and none one tick ahead in a gap at g that holds, or
    is followed at g by, a control for g (none for t=1 before any run); `given_ahead` counts the controls that break
    this. A control the run never executed (given after its last run, or for a tick past its end) has no line in the
    trace, and the replay at the controls' ticks leaves it out. A clock change at t=63 that re-times the leader's heartbeat to t=64, followed in the same gap by a crash given
    for t=64, is such a case: in the run the crash comes before the heartbeat; at its own tick, after it.

## Alternatives

- **Re-execution by name** (the file names a plan, a scenario, a cluster, and a seed, and the replay runs the scenario's
  code). It needs the scenario's code and checks nothing the plan does not already check: it is a plan with one run. The
  run file replays the inputs a scenario produced, so a demo whose schedule later changes still replays its old files.
- **A file of the run's events** (every delivery, timer firing, and draw), from which each node, or the run, is re-driven
  without the network or the generator. It would show that a node is a function of what it received, the basis of
  record-and-replay debugging. But re-driving needs every message body back as an object: 17 message records with log
  entries, request identities, snapshots, memberships, and sessions inside, whose text the trace prints for people. Inputs
  need seven.
  Left for later.
- **Draws recorded instead of the seed.** On the same build the draws are a function of the seed and the code; recording
  them adds nothing that the per-domain counts and the trace's SHA-256 do not already check.
- **The controls at the ticks they take effect**, which the trace already shows (`CRASH`, `HEAL`, `INPUT` lines). Wrong
  wherever a control was given ahead of its tick in the sense of item 11: it then sits ahead of every event queued later
  for that tick, and replayed at its tick it comes after them. EXP-0043's control measures it.
- **The lab script inside a lab run's file, beside the calls.** Two descriptions of one run that could disagree; the
  script is derived from the calls instead, and the laboratory checks that its replay gives the recorded trace.
- **The generic setup lines in a lab run's file too, beside its header.** A lab file's meaning would then not depend on
  how this build turns a lab header into clients (`LabSetup.policy`). Equality is promised on the same build only, and
  the header alone keeps lab files short and is what the laboratory reads.
- **JSON or a binary format.** The JDK has no JSON parser (ADR-0011); a binary format is opaque to a reader and to
  `sha256sum`. Text matches scripts and plans.
- **Files a person may edit.** A run file is evidence; the file's SHA-256 refuses an edited one. The input languages for
  people are lab scripts and plans.
- **Replay across builds as a promise.** A code change may change any run; the build is reported instead.
- **Failed runs as files** (a callback failure, a budget exhausted). Useful for bug reports, but such a run stops inside a
  tick, which no list of calls can reach; refused for now.
- **`out=FILE` on every demo's command line.** Fourteen demos would each change to expose their cluster; every demo is a
  catalog scenario, and a one-scenario, one-seed plan records it.
- **Opening a demo's run in the laboratory.** A demo's clients have their own policies and operations, which a lab setup
  cannot express; the laboratory opens its own runs, and `replay` shows the others.
- **A file chooser in the window, or saving the window's position.** The `ui` package may not do file I/O (ADR-0010); `out=`
  keeps I/O in `app` and the walkthrough deterministic. The tick the window was at is a viewer's state, not part of a run.

## Consequences

- `network`: `Control`, `StreamDraws`; `SimulatedNetwork.controls()`, `events()`, `streamDraws()`. `consensus`:
  `ClusterSetup`; `RaftCluster.of`, `setup()`. `visualization`: `LabSetup.clusterSetup()`; `LabSession` builds from it;
  `LabScript.header` and `parseHeader` public. `ui`: `LabController.following`, `saveWith`, `canSave`, `save`; Save run in
  the inspector. `app`: `RunFile`, `RunCommands`; `record`, `replay`, `replay-check`, `lab FILE.run`, `lab ... out=FILE`;
  `ChronosApplication.runSaver`, `openRun`, and `labController` (public, for the walkthrough). The engine's behavior, the
  trace, the script and plan formats, and every committed table are unchanged.
- **Limits:**
  - Run files cover runs of a `RaftCluster` built without given logs: every demo but `flood` and `ordering`, every plan
    run, every laboratory session. A network driven alone (tests) has no file.
  - Equality is promised on the build that wrote the file.
  - A run that stopped early has no file.
  - The network keeps the whole trace in memory while it runs, so very long runs are bounded by memory, not by the file.
  - A file says its name and setup, not the plan and run it came from: `record PLAN DIR` numbers files in plan order.
  - The laboratory opens only its own runs; a demo's run is replayed with `replay`.
  - Notes are compared as text; nothing reads a note back from a file.
  - The file's SHA-256 is not a signature (item 5).
  - A replay compares the trace and the file's counts (item 10), not the nodes' state beyond what the trace shows.
  - The replay at the controls' own ticks equals the run only under item 11's condition; a driver must keep to the
    network's door (item 3's premise): one that changed a node or a client directly would make a run its file cannot
    replay.

## Validation

- **The network's record:** calls in order, runs merged, refused controls not recorded, a stopped run and a control
  before the start refused, a run refused for its arguments not counted as stopped, events and draws by domain counted by
  hand; the given tick decides the order within a tick (a heal given ahead delivers what the same heal at its tick drops).
- **The setup:** captured and rebuilt (the same trace), operations at the start, spares in order, no setup from given
  logs.
- **The file:** its lines for a hand-built run; every control and input kind written and read back (the lab's words
  equal to `LabAction.line()`); the configuration's keys equal the lab header's; strict refusals, each with its line,
  resealed lab headers in another form, unknown nodes, and setups that do not build among them; non-ASCII text under its
  SHA-256; replays that match, mismatch (the line, the counts, or the draws named), and stop; the build reported; a
  control given ahead against the replay at its tick, the clock change and the crash of item 11 among them; what the
  laboratory opens and refuses.
- **Commands:** `record` of a script and of a plan's runs, `replay` of a file and a directory, `replay-check`'s measures,
  the command lines and their exit status, the laboratory's open and save (`lab FILE.run out=FILE`), the Save run button.
- **Fixtures in `verify`:** `replay` of a lab run with its trace and of a demo's run with its digest alone, and the exit
  status of a mismatching and of a refused file.
- **The walkthrough** saves a run after a click back and opens it again under Xvfb.
- **A mutation probe** and **EXP-0043**.

## Relationships

Builds on [ADR-0001](0001-deterministic-event-loop.md) (order by tick and insertion), [ADR-0007](0007-seeded-variability.md)
(keyed streams), [ADR-0008](0008-timers-and-raft-elections.md) and [ADR-0009](0009-replication-recovery-partitions.md)
(scenario control outside callbacks), [ADR-0010](0010-swing-laboratory.md) (scripts, parity, the `ui` rules),
[ADR-0011](0011-experiment-runner.md) (plans, provenance), and [ADR-0037](0037-time-axis-in-the-laboratory.md) (the
recording ahead). Answers the open question "What event schema enables replay?" for runs on the same build; replay across
builds, or of one node from its events, stays open.

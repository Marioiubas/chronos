---
title: "OOP design decisions mapped to code"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-10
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

## v0.2: the network owns a scheduler instead of being one

[SimulatedNetwork](../../src/main/java/chronos/network/SimulatedNetwork.java) holds a
private `DeterministicScheduler` (composition). It does not extend it or expose it.
If nodes could reach the scheduler, they could schedule arbitrary events or read the
queue, and "nodes communicate only by messages" would be a convention rather than a
guarantee. Deliveries are ordinary scheduler events, so ordering, budget, and failure
behavior are reused without being re-implemented.

## Strategy and capability: `NodeBehavior` and `NodeContext`

[NodeBehavior](../../src/main/java/chronos/network/NodeBehavior.java) is a **strategy**.
The network calls `onStart`/`onMessage` without knowing whether the node is the flood
demo, a test probe, or (in v0.3) a Raft node, which is a real substitution need.
[NodeContext](../../src/main/java/chronos/network/NodeContext.java) is a **capability**
interface: a node receives exactly what it may use (`self`, `now`, `neighbors`, `send`).
The private `Context` implementation also refuses to send outside that node's own
callback, so a node cannot keep a context and act later, or act as another node.
This is least privilege, enforced in code rather than by convention.

Behaviors come from a factory (`Function<NodeId, NodeBehavior>`), one per node. The
network rejects a shared instance, because two "nodes" sharing one object would
share memory, which real distributed nodes cannot.

## Values, records, and when not to use a record

`NodeId`, `Message`, and `Link` are records: their identity is their values, and
validation runs once in the compact constructor. `Topology` is a **final class**,
because it keeps a derived private lookup index, and a record exposes all of its
fields. It copies its inputs and exposes only sorted, unmodifiable lists. Changing a
caller's list later cannot change the network.

## Open versus sealed interfaces

`MessageBody` is **open**: tests and future consensus code must add payload types.
`TraceEvent` is **sealed**: the network owns the closed set `Sent`, `Delivered`,
`Dropped`. `TraceFormat` and the tests use an exhaustive `switch` with record
patterns, so adding an event kind becomes a compile error until every consumer
handles it. Choosing between the two is a design decision about who is allowed to
extend a type.

## Data separate from presentation

Trace events are plain data; [TraceFormat](../../src/main/java/chronos/network/TraceFormat.java)
turns them into text. The future Swing view can present the same events differently
without changing the network.

## v0.2.1: randomness as an owned, injected object

[SplitMix64](../../src/main/java/chronos/simulation/SplitMix64.java) is a small class
that encapsulates one mutable `state`. Nobody reaches for a global generator: the
network creates a keyed stream per link and keeps it private, and `NetworkConditions`
(a validated record) is passed in through the constructor (dependency injection
without a framework). The `FIXED` constant is a named, ready-made configuration,
so callers never pass "magic zeros".

The generator is written out in the project rather than borrowed from the JDK. That
is a deliberate trade: fifteen more lines in exchange for output that can never
change under a JDK upgrade, and code the student can explain line by line.
`DropReason` is an enum rather than a boolean because each value has its own
meaning and trace label; v0.3 and v0.4 added `node-down` and `partitioned` without
touching existing code paths.

## v0.3: role as state, not inheritance (implemented)

[RaftNode](../../src/main/java/chronos/consensus/RaftNode.java) changes
follower → candidate → leader during one lifetime, so `Role` is an **enum field**,
not a `FollowerNode`/`LeaderNode` hierarchy. With subclasses, every transition would
need a new object, its identity and durable state would have to be copied across,
and a stale reference could keep talking to the "old" role. Transitions are short
private methods (`startElection`, `becomeLeader`, `stepDown`) that change the field
and the timers together, which is where the invariants live.

Fields are grouped by Raft's own distinction: **durable** (`currentTerm`,
`votedFor`, `log`) versus **volatile** (`role`, `votesReceived`, `leader`). The
grouping was documentation in v0.3 and became behavior in v0.4: recovery keeps the
first group and resets the second.

## v0.3: closed message set inside an open extension point

`MessageBody` stays open, so any package can define payloads. Consensus then
declares its own **sealed** `RaftMessage extends MessageBody`. The network can carry
anything, but `RaftNode.onMessage` switches over exactly four Raft messages, and
the compiler checks that switch is complete. The same pattern made the network's
`TraceEvent` gain a sealed `MessageEvent` group. Older code that switched over
"all events" stopped compiling until it handled timers, notes, and crashes. That
compile error is the point of sealing: the type system finds every place that
must change.

## v0.3: fail loudly on impossible states

Some states should be impossible under the protocol, for example two leaders in one
term or a leader's election timer firing. `RaftNode` throws instead of quietly
"recovering". The scheduler then freezes the run, so a protocol bug cannot hide
inside a long trace. Typed `RaftState` observations make the remaining invariants
checkable by a separate monitor (`RaftInvariants`) rather than by parsing text.

## v0.4: durable versus volatile, made real by one method

In v0.3 the field grouping in `RaftNode` was only documentation. Since v0.4 it is
behavior, with a single place to read it. The network keeps the behavior object
across a crash, because the object stands for the node's disk plus its memory, and
calls `onRecover`. That method resets exactly the volatile fields:
- role, votes, and known leader;
- `commitIndex`, `lastApplied`, and the state machine;
- `nextIndex` and `matchIndex`.

It keeps `currentTerm`, `votedFor`, and `log`. The test
`recoveryKeepsDurableStateAndRebuildsTheStateMachine` checks both groups. The
mutation probe deleted the reset lines for the commit index, applied index, state
machine, leader, and role one at a time. The tests caught each one; the role
needed a new test, `recoveredLeaderReturnsAsAFollower`. The alternative
would be a separate `Disk` object, which is more realistic. It would also add I/O
modeling before anything needs it
([ADR-0009](../05-decisions/0009-replication-recovery-partitions.md)).

## v0.4: a facade that composes but never steers

[RaftCluster](../../src/main/java/chronos/consensus/RaftCluster.java) owns one
`SimulatedNetwork` and one `RaftNode` per member (composition). It offers read-only
views: `currentLeader`, `logs`, `violations`. Three demos and the cluster tests
needed the same wiring and the same "who leads now?" question, so the class
removes real duplication. It is not a layer added for its own sake. It has no
method that sends a message or changes a node. Scenario control still goes
through the network, so the protocol cannot be "helped" by the harness. A second
constructor starts members from given durable logs. The mutation probe showed
why it is needed: without an impossible starting state, no test could show that
`violations()` includes the final-log checks. It lives in
`consensus` rather than `app` because tests in `consensus` use it and the package
rules forbid `consensus → app`.

## v0.4: scenarios as phased scripts

`ReplicationScenario` and `PartitionScenario` run to a time and inspect the state
reached so far. They then schedule the next fault or command, and run again. This
is how a client that "finds the leader" is modeled without giving nodes any
knowledge of the script. Each decision uses only the past, so the run stays
deterministic, and the trace shows every input as an `INPUT` line.
`Placement` is an enum with behavior (`label`, `parse`). The command-line text and
the scenario share one source of truth.

## v0.4: typed observations as the test oracle

`EntryAppended`, `EntryApplied`, and `CommandRejected` are records implementing
`Observation`. The same objects feed three consumers:
- the trace text (`NOTE` lines);
- the invariant monitor (state-machine safety and apply order);
- the tests, which assert on observations instead of parsing strings.

A new fact about a node needs a new record, not a new string format.

## v0.5: owning Swing components instead of extending them

The usual Swing tutorial writes `class LabPanel extends JPanel`. Chronos does not.
[LabPanel](../../src/main/java/chronos/ui/LabPanel.java),
[ClusterCanvas](../../src/main/java/chronos/ui/ClusterCanvas.java), and
[Inspector](../../src/main/java/chronos/ui/Inspector.java) are plain classes that
*own* their components and hand them out through `component()`.

- **Inheritance would expose too much.** A `JPanel` subclass inherits hundreds of
  public methods. Any caller could resize it, re-parent it, or replace its
  layout, behind the class's back. Composition exposes only what the laboratory
  means: `show`, `snapshot`, `nodeAt`.
- **The compiler agreed.** Swing components are `Serializable`, so a subclass
  with ordinary fields fails `-Xlint:all -Werror`. A one-file probe showed this
  before any UI code existed.
- **Overriding is still allowed where it is the real extension point.** Custom
  painting overrides `paintComponent` in one small anonymous `JComponent` that
  calls back into the canvas.
- **A lesson from this exact spot.** The first version called the canvas method
  `paint`. Inside the anonymous class, that name resolved to the component's
  *own* inherited `paint`, so painting recursed until the stack overflowed. The
  first headless `render` caught it, and the method is now called `draw`.
  Inheritance brings names into scope that you did not write.

## v0.5: a controller without Swing

[LabController](../../src/main/java/chronos/ui/LabController.java) owns the
UI's state: the session, the selection, the latest view, and a message. It has
methods such as `crashSelected()` and `canHeal()`, and it imports no Swing
class. The buttons only call it.
- So every rule ("Crash needs exactly one live node selected") is tested
  without a display.
- The panel becomes a thin binding from buttons to methods and from views to
  widgets.

This is the model–view–controller split, applied only as far as it pays.

## v0.5: a view model, not the domain model

The window never sees a `RaftNode`. It sees
[ClusterView](../../src/main/java/chronos/visualization/ClusterView.java) and
`NodeView` records, built fresh after each change. `NodeView.Status` merges the
Raft role with the crash state (leader, candidate, follower, *down*), because
that is what the canvas colors. It is a concept of the view, not a copy of
`Role`.

The package rules enforce the boundary: `ui` may not import `consensus`,
`network`, or `simulation`, so it *cannot* reach around the read model.

## v0.5: user input as data

Each control the user applies becomes a sealed
[LabAction](../../src/main/java/chronos/visualization/LabAction.java) record. The
session's [LabScript](../../src/main/java/chronos/visualization/LabScript.java) is
setup + actions + end tick, which is just data.
- It can be printed, saved, parsed, replayed headlessly, or rewound by
  re-execution.
- Turning commands into values is what makes "the window and the command line
  produce the same trace" a testable statement instead of a hope.

## v1.0: the interface lives with its consumer

[Scenario](../../src/main/java/chronos/experiment/Scenario.java) is declared in
`experiment`, the package that *calls* it. The implementations live in `app`,
which already owns the demos
([ScenarioCatalog](../../src/main/java/chronos/app/ScenarioCatalog.java)).
- If the interface lived in `app`, the runner would have to import `app`, the
  composition root, and the dependency would point upward.
- With the interface beside the runner, `app → experiment` is the only edge.
  The runner can be tested with tiny fake scenarios, and it knows nothing about
  partitions or lab scripts.

This is dependency inversion as a concrete placement decision, not a layer.

## v1.0: one small record instead of a class per scenario

Four demos and any number of lab scripts must each become a `Scenario`. Instead
of four adapter classes, `ScenarioCatalog.Named` is a record holding a name and a
`Function<NetworkConditions, ScenarioRun>`, and it implements the interface by
calling that function. Each demo is then one lambda.
- The variation between scenarios is only *what runs*, which is exactly what a
  function value expresses.
- A class per scenario would add four files with one line of difference each.

## v1.0: an enum whose constants are the vocabulary

[Metric](../../src/main/java/chronos/experiment/Metric.java) is the list of
everything a run can be measured by. Plans and charts name metrics by
`column()` text, and `Metric.parse` turns it back into a constant, so a typo in a
plan fails at load time with "Unknown metric". It does not fail later as an
empty column.
[RunMetrics](../../src/main/java/chronos/experiment/RunMetrics.java) stores the
values in an `EnumMap` (declaration order, never hash order). Its constructor
rejects a map that lacks any metric, so "every metric has a value or an explicit
empty one" is an invariant, not a hope. A missing value is an
`OptionalLong.empty()`, never a fake zero: a run with no leader has no "time to
first leader".

## v1.0: pattern matching over the trace

`RunMetrics.of` computes every metric with one `switch` over the sealed
`TraceEvent`, using record patterns such as
`Observed(SimTime time, _, RaftState state)`. The compiler checks the switch
against the sealed hierarchy, and metrics are computed from typed facts, never by
parsing printed text. The same `RaftInvariants.leaders` method that the monitors
use counts leader terms, so the metric and the safety check cannot disagree on
what a leader is.

## v1.0: a self-contained chart package

[BarChart](../../src/main/java/chronos/chart/BarChart.java) draws only its own
[ChartData](../../src/main/java/chronos/chart/ChartData.java) records, and
`check-architecture` forbids `chart` from referencing any other chronos package.
The conversion from experiment summaries to bars lives in `app`
(`ExperimentCommands.chart`).
- The chart can be tested with three hand-made bars, with no Raft at all.
- The same class could draw any other bar data.
- Its geometry (`plot()`, `y(value)`, `bar(index)`) is package-private and
  tested by numbers. The pixels are tested by reading the image back.

The v1.0 mutation probe also removed code: a whole-number branch and a
floating-point tolerance changed no output for any value the app can produce.
Code that no test or input can distinguish is code the student would have to
defend without evidence.

## v1.1: one immutable flag, two experiment arms

PreVote is a component of the [RaftConfig](../../src/main/java/chronos/consensus/RaftConfig.java)
record, not a subclass such as `PreVoteRaftNode`. That choice has consequences:
- **The old constructor keeps its meaning.** `new RaftConfig(20, 40, 8)` means
  "off", so every earlier call site, trace, and dataset is unchanged. The
  experiments' control arms prove it row for row.
- **`withPreVote(true)` returns a new record.** It is a "wither", the usual way
  to "change" an immutable value. No caller can switch PreVote on behind a
  running cluster's back.
- **One class, one code path.** With a subclass, the election logic would be
  split across two classes that must agree on every other rule. With a flag,
  the difference is one `if` in `onTimer` and the methods it reaches.

## v1.1: a new role, found by the compiler

`PRE_CANDIDATE` is a fourth `Role` constant, and `PreVote`/`PreVoteReply` are
two more records in the sealed `RaftMessage`.
- Adding them did not compile until every exhaustive `switch` handled them: in
  `RaftNode.onMessage`, in the read model's role-to-status mapping, and in the
  canvas colors.
- The type system listed the places that had to change. A boolean flag such as
  `boolean preVoting` would have compiled everywhere and been wrong in the
  window.

## v1.1: a proposal is not a term

Raft's universal rule ("a message with a higher term makes you adopt it")
would be wrong for a pre-vote: the term it carries is a question, not a fact.
- The exception lives in one small predicate, `isProposal(body)`, used in the
  one place the rule is applied. It is not scattered through the handlers.
- A test checks each side: a grant for another proposal is neither adopted nor
  counted, and a refusal carrying a real higher term *is* adopted.

## v1.1: answering a question changes nothing

`onPreVote` only computes a yes or no and sends it. It changes no term, vote,
or timer. This is command–query separation inside a protocol: asking "would you
vote for me?" must not have the side effects of a vote.
- The test `grantingAPreVoteChangesNothing` checks the timer too: a reset would
  move the node's own timeout from t=6 to t=8.
- That non-effect has a measurable cost. Two pre-candidates can both pass and
  split the real vote, which EXP-0013 and EXP-0014 quantify.

## v1.2: two independent flags, four configurations

CheckQuorum is a fifth component of `RaftConfig`, next to `preVote`.
- **Each wither changes only its own flag.** `withCheckQuorum(true)` keeps the
  PreVote setting, and the other way round. A test checks all four
  combinations, because a wither that silently reset the other flag would be an
  easy mistake.
- **Why two booleans and not one enum of four modes:** the two rules touch
  different moments.
  - PreVote decides what a node does when its *election* timer fires.
  - CheckQuorum decides what a *leader* does when its quorum timer fires.

  They meet in one place, a stepped-down leader's next election timeout, and
  the existing `onTimer` branch already handles that. An enum would have to
  grow with the square of every new option.

## v1.2: a timer is a question asked on a schedule

CheckQuorum needed no new role and no new message. It is one timer, `quorum`,
and one set of peers.
- **Minimal state.** The question "did a majority answer since the last check?"
  is asked at fixed points. The leader therefore keeps a set that is emptied
  every window, not a timestamp per peer. ADR-0013 records the cost: detection
  takes up to two windows.
- **The timer lives exactly as long as the role:**
  - `becomeLeader` starts it;
  - `stepDown` cancels it;
  - `onTimer` fails loudly if it ever fires on a non-leader.

  The mutation probe shows that guard is unreachable, and it is kept on
  purpose, like PreVote's guard on a leader's election timer.

## v1.2: the monitor learns a rule that used to follow for free

Before CheckQuorum, a leader stopped leading only by meeting a higher term. "A
node leads a term at most once" then followed from monotonic terms, and needed
no check. CheckQuorum lets a leader stop in its own term, which breaks that
argument.
- `RaftInvariants` therefore checks the property directly: after a node's
  leadership of a term ends, the node never leads that term again, not even
  after a crash and recovery.
- **The lesson:** a new feature can turn a derived property into one that needs
  its own check.

## v1.2: an experiment must be able to show the benefit

EXP-0002's schedule sends its only command to the old leader 10 ticks after the
cut. CheckQuorum cannot act that soon, so that schedule could show CheckQuorum's
costs but never its benefit.
- The `stale-leader` scenario was designed in the ADR, before the code:
  commands keep arriving after the leader *should* have stepped down.
- Its bound of at most three lost commands was derived from the rule before the
  run, and it held exactly. Designing the measurement is part of designing the
  feature.

## v1.2: extract on the second use

The partition scenario's "wait for the first leader" loop was needed again by
`stale-leader`. It moved into `PartitionScenario.runToFirstLeader`, which
returns a small `Start` record (the tick and the events run), instead of being
copied.
- **What protected the move:** the partition test that pins `delay=21`. The
  experiments' control arms, byte-identical to EXP-0002, show the partition runs
  did not change.

## v1.3: measure after the fact, from facts already recorded

A `Timeline` is computed from a *finished* run's typed trace. Nothing is
sampled while the simulation runs.
- **The engine stays unaware of measurement.** No hook, callback, or counter
  was added to `network` or `consensus`. Every series is a function of facts
  the trace already holds: state observations, applied entries, crashes,
  recoveries, partitions, and heals.
- **The same run gives both views.** `ExperimentRunner.execute` runs each
  scenario once, then measures the finished run twice: end-of-run metrics and
  the timeline. Running twice would cost time and could hide nondeterminism.

## v1.3: one class with a tiny private state machine

`Timeline` keeps a small mutable `NodeState` per node while it replays.
- **The mutable part stays private.** The replay loop is the only writer.
  Callers get read-only answers: `value(series, tick)` and `metric(...)`.
- **Why not a record:** a record would expose its arrays, and arrays inside
  records are not immutable.
- **One deliberate exception fails loudly:** two leaders able to commit at
  once. That would contradict election safety, so the timeline refuses to
  continue instead of choosing one.

## v1.3: new outputs beside old ones, not inside them

The time metrics could have been extra columns in the run table. They went into
a separate `timeline` table instead:
- all six earlier datasets still regenerate byte for byte;
- `experiment PLAN` prints what it always printed;
- a plan opts in to the new files with `series` lines.

Extending without modifying is the open–closed principle applied to file
formats.

## v1.3: a definition is a decision

`available` means: the up nodes on the leader's side are a majority of all
members, and none of them holds a higher term.
- **The definition was chosen before the data**, in ADR-0014, along with what
  it cannot see: message loss.
- **The data then found an edge of a related definition:** "unavailable ticks
  are counted from the first available tick" (EXP-0017, seed 14). It was
  recorded, not quietly redefined after the run.
- **Validated against independent evidence:**
  - the golden master's hand-checked trace;
  - EXP-0011's manual replays of 12 runs.

## v1.4: a value object for a configuration axis

`ClusterShape` is a record of four numbers: nodes, minimum and maximum
timeout, and heartbeat.
- **It validates through the type that will use it.** Its constructor builds a
  throwaway `RaftConfig`, so the timing rule (`1 ≤ heartbeat < minimum ≤
  maximum`) lives in one place, as `Variation` does with `NetworkConditions`.
- **It changes only what it owns.** `applyTo(config)` replaces the timing and
  keeps PreVote and CheckQuorum. The two option flags and the shape are
  independent axes, so a plan can combine any arm with any cluster.
- **One source of text.** `format()`, `parse()`, `tag()`, and `cells()` are the
  plan line, its reader, the file-name tag, and the table cells. Round trips
  are tested, so a plan written by `format()` reads back equal.

## v1.4: an interface grows by what its callers need

`Scenario` gained `shape()`, `minimumNodes()`, and a shape parameter on
`run`.
- **Each addition has a caller:** the runner uses `shape()` for plans without
  `cluster` lines and `minimumNodes()` to fail before any run.
- **No default methods.** A default `minimumNodes()` of 1 would have let a new
  scenario forget its real limit. Every implementation must state it.
- **The demos stay functions.** `ScenarioCatalog.Named` still holds a name and
  a lambda (now a `BiFunction` of conditions and shape), plus the two facts.
  No class per demo was needed (v1.0's decision still holds).

## v1.4: fail before the schedule means nothing

A partition demo keeps a two-node side. On four nodes that side is not a
minority, so the demo would run and report a meaningless result.
- **The demo refuses** (`IllegalArgumentException`, "needs at least 5 nodes").
- **The runner refuses earlier,** for the whole plan, before the first run,
  so a mistake never costs an hour of runs.
- **One shared helper** (`RaftScenario.cluster`) builds every demo's cluster
  and checks its minimum, so the four demos cannot drift apart.

## v1.4: keep the old format when nothing varies

The four cluster columns appear only in plans with `cluster` lines.
- **Why:** the eight committed datasets must regenerate byte for byte. Adding
  columns with constant values would have broken that for no information.
- **The cost:** two table layouts. `ExperimentRunner.runColumns(plan)` and
  `groupColumns(plan)` are the only places that decide which one, and charts
  find columns by name (`ResultTable.rowsWhere`), not by position.

## v1.5: a client is just another node behavior

`RaftClient` implements the same `NodeBehavior` interface as `RaftNode`.
- **No new mechanism in the network.** Its requests are messages, its retry
  timeout is a named timer, and its outcomes are observations. Loss, crashes,
  partitions, and the trace treat it like any node.
- **Polymorphism without a hierarchy.** The network calls `onMessage` and
  `onTimer` without knowing whether a server or a client answers.
- **`RaftCluster` decides who is a member.** A factory method
  (`withClients`) names the client nodes; every other node gets a `RaftNode`.
  Majorities, logs, and monitors keep counting members only.

## v1.5: a value that may be absent, printed as before

`LogEntry` and `EntryApplied` gained a nullable `RequestId`.
- **Why nullable, not `Optional`:** the code base already uses null for "none"
  in value records (`RaftState.leader`, `CommandRejected.leaderHint`), and the
  constructors validate everything else.
- **Overridden `toString`:** a record prints all its components. Without an
  override, every golden trace would have changed by `, request=null`. The
  override prints exactly the old text when there is no request, and the
  tests pin both forms.
- **Equality includes the request:** two entries with the same command from
  different requests are different entries, which the monitor's state-machine
  check relies on.

## v1.5: state that is derived, not stored

The sessions (each client's executed sequence numbers) live in the state
machine, next to the list of applied commands.
- **Volatile on purpose:** a recovery clears them and rebuilds them by applying
  the log again. Because every server applies the same log in the same order,
  every server reaches the same decisions, with nothing extra on disk.
- **One observation per applied index:** `EntryApplied` carries a `duplicate`
  flag rather than a second note. The monitor can then judge each index on its
  own: "executed twice in one incarnation" and "ignored before ever executed"
  are both violations.
- **A changed definition kept compatible:** `converged()` now compares the
  applied index with the log length. Without duplicates the old and new
  definitions agree, so no earlier result moved.

## v1.5: one policy, three modes

The client's three modes differ in two decisions only: whether to retry, and
whether a retry gets a new sequence number.
- **An enum, not three classes.** The policy is one small state machine; a
  hierarchy would duplicate it to vary two lines.
- **Comparable by construction:** EXP-0020 found at-least-once and
  exactly-once runs identical in traffic, pair by pair, because nothing else
  differs.

## v1.6: an optional component in a value object

`ClusterShape` gained an `OptionalLong latency`.
- **Why optional here, when v1.5 used null:** a missing latency is a normal
  case with a meaning ("keep the scenario's own"), asked for by every caller.
  `latencyOr(own)` names that rule once, so the six scenario functions cannot
  each spell it differently. `RequestId` stayed nullable because the records
  around it already used null.
- **A second constructor keeps old call sites.** The four-number constructor
  means "no latency", as the shape meant before, so v1.4's code and tests did
  not change.
- **Equality includes the latency:** the same timing on latency 2 and on
  latency 4 are different clusters, and a plan may list both.

## v1.6: a rule over a list belongs to the list's owner

"Every cluster line names a latency, or none does" is checked in
`ExperimentPlan`'s constructor, not in `ClusterShape.parse`.
- **One line cannot know the others.** The rule is about the plan, so the plan
  enforces it, and a plan built in code is checked like a parsed one.
- **One place decides the columns:** `ExperimentPlan.clusterColumns()`. The
  runner and the report ask the plan or the shape (`columns()`, `cells()`),
  and never assume four columns.

## v1.6: parameters that cannot be swapped silently

The demos' `run` methods and `RaftScenario.cluster` take the latency as a
`long`, after the node count and minimum (`int`s).
- A call with the two swapped would not compile: Java does not narrow a `long`
  to an `int` implicitly. The order is a small, free guard against a mistake no
  test would notice on the default values.

## v1.7: an echo instead of a guess

ReadIndex needs to know that a reply answers a heartbeat sent *after* a read
arrived. `AppendEntries` and `AppendReply` gained a `probe` number that the
follower copies.
- **Why not count replies by time:** with jitter a late reply can answer an
  earlier heartbeat. An echo makes the question exact.
- **Compatibility by printing:** a record prints every component, so the field
  would have changed every golden trace. As with `LogEntry`'s request (v1.5),
  an overridden `toString` prints the old text when the probe is 0, and a
  second constructor keeps the old call sites.
- **State that waits:** a leader keeps its waiting reads in two lists
  (`awaitingCommit`, `awaitingConfirmation`) of a small private class. They are
  volatile: a crash loses them and a step-down refuses them, so no read
  outlives the leadership that accepted it.

## v1.7: one judge for two consumers

Whether a read was stale is a definition, and two places need it: the monitor
(a `READ_INDEX` read must never be stale) and the metrics (`stale_reads`).
- **`Reads`** computes every read's outcome from the trace once, in
  `consensus`, and both use it. A second copy of the rule in `experiment` could
  drift from the monitor's.
- **It reads the trace incrementally** (`accept(event)`), so the monitor can
  report each violation in trace order, and the metrics simply collect all
  outcomes (`Reads.of`).
- **The key-value view is one helper** (`KeyValue.valueOf`), used by the
  servers to answer and by the judge to check.

## v1.7: a client that takes input

A client now also accepts operations as `ClientCommand` input, queued behind
the one in progress.
- **Why:** the scenario must decide *when* a user asks (after the write was
  acknowledged), while the client decides *how* (whom to ask, when to retry).
  This mirrors how scenarios already hand commands to servers.
- **One policy for both kinds:** reads reuse the write path's guess, timeout,
  and hint rules; only the retry decision differs (a read is always retried,
  with a new number, because it changes nothing).

## v1.8: a transfer is two fields of the leader

A leader in the middle of a transfer is still a leader, so the transfer is not a
new `Role`. `RaftNode` keeps `transferTarget` (null when none) and
`timeoutNowSent`.
- **Why not a role:** every rule about leaders (heartbeats, commit, CheckQuorum,
  the monitor's one-leader-per-term check) still applies while transferring. A
  new role would have to copy them all.
- **One question for every client path:** `acceptsClients()` (leads and is not
  transferring) and `hint()` (the target while transferring, else the known
  leader) serve requests, queries, and commands alike.
- **The end of a leadership ends the transfer:** `stepDown` cancels the
  `transfer` timer and clears the target, so the timer can never fire on a
  follower, and that would be an invalid state that fails loudly.

## v1.8: a request as input, an order as a message

`TransferLeadership` is scenario input, like `ClientCommand`; `TimeoutNow` is a
`RaftMessage` between servers.
- **Who decides:** an operator (the scenario or the lab user) decides *that*
  leadership should move; the protocol decides *how*. Input keeps that line.
- **Rejections are observations, not exceptions:** the node can only judge the
  request when it arrives (is it still the leader? is it busy?), so it records
  `TransferRejected` with a reason. A target outside the cluster is invalid
  input and throws.
- **The sealed `RaftMessage`** made the compiler list every `switch` that had to
  learn the new message.

## v1.8: a set of optional metric groups

With a third optional group, `ExperimentPlan` replaced its two booleans
(`measureClients`, `measureReads`) by a set of `Metric.Group`s and
`measures(group)`.
- **Why:** one flag per group meant a new constructor and a new branch in every
  consumer each time; a set needs neither, and the plan file format did not
  change.
- **The run group is never in the set:** it is always measured, and the record
  rejects it, so there is one way to say "run metrics".
- **The same order everywhere:** `format()` writes the `metrics` lines in the
  enum's order, whatever order a file used, so a plan prints the same way after
  a round trip.

## v1.9: a snapshot is a value, and the log starts after it

`Snapshot` is an immutable record: the index and term it covers, the key-value
state, the sessions, and how many commands ran. `RaftNode` keeps the latest one
and a list of the entries after it; indexes stay absolute.
- **Why absolute:** messages, the trace, the monitor, and the laboratory all
  name entries by index. Renumbering after every snapshot would change what
  every one of them means.
- **One way in:** every read of the log goes through `entryAt`, `termAt`,
  `lastIndex`, `hasEntry`, and `truncateFrom`, which add the offset. Reading an
  entry the snapshot replaced is an invalid request and throws, instead of
  quietly reading the wrong entry.
- **The record copies its maps** and wraps them unmodifiable, so a snapshot
  never changes after it is taken, and the live state can keep changing.

## v1.9: the state machine keeps its state, not only its history

Before v1.9 the state machine was the list of executed commands, and a read
replayed it. A snapshot needs the state itself, so `RaftNode` keeps `values`
(each key's last value) and applies each command to it (`KeyValue.apply`).
- **The history stays, since the last snapshot:** `appliedCommands()` lists the
  commands run since then, and `executedCount()` adds the snapshot's count. The
  trace's node lines print the count, so they read as before.
- **Reads come from `values`,** which also covers what a snapshot replaced.
  `Reads`, in the monitor, still replays the executed log from the trace: it
  checks the state machine against an independent computation.

## v1.9: "not named" is not "zero"

`RaftConfig` gained `snapshotThreshold`, with 0 meaning never; `ClusterShape`
gained an `OptionalInt snapshot`.
- **Why the shape's is optional:** a cluster line that names no threshold keeps
  each scenario's own, while `snapshot=0` turns compaction off. A plain `int`
  could not say "keep yours".
- **Old constructors stay:** `RaftConfig`'s five- and three-argument
  constructors fill in 0, so every earlier caller and every earlier dataset
  keep their meaning; `withPreVote` and `withCheckQuorum` keep the threshold.
- **All or none:** like a latency, either every cluster line of a plan names a
  threshold or none does, so the tables have one set of columns.

## v1.10: the membership is derived from durable state, and cached

A server's membership is a function of its log, its snapshot, and its
bootstrap membership (ADR-0021). `RaftNode` keeps it in two fields,
`membership` and `membershipIndex`, as a cache of that function.
- **Why cache it:** every vote, commit, and quorum check needs it. Scanning the
  log for the latest configuration entry each time would cost a pass over the
  log per message.
- **Why it stays correct:** it is refreshed exactly where the durable state
  changes:
  - a leader's own configuration entry;
  - a follower's appended configuration entry or a truncation at or below it;
  - an installed snapshot.
  A crash changes no durable state, so recovery reloads nothing.
- **One deliberate gap:** a compaction keeps the index of the configuration
  entry it compacted, rather than moving it to the snapshot's index. Either is
  committed; keeping it avoids a meaningless observation.

## v1.10: a sealed pair of changes

`MembershipChange` is a sealed interface with two records, `AddServer` and
`RemoveServer`. Each knows whether it changes a membership (`changes`) and
what it makes of one (`applyTo`).
- **Why not one record with a flag:** the two differ in more than direction.
  An addition needs a learner and catch-up rounds; a removal is ready at once.
  The leader's `switch` over the sealed type is exhaustive, so a third kind of
  change could not be forgotten silently.
- **`Membership` is a value:** an unmodifiable sorted set with `isMajority`,
  which counts members only. Every majority in the server goes through it, so
  "only members count" is written once.

## v1.10: one predicate decides whether a server stands

`stands()` says whether a server may start elections: it knows a membership,
and is a member or does not know its removal to be committed.
- **The election timer follows it:** `resetElectionTimer` draws only for a
  server that stands, and cancels otherwise, so a spare draws nothing and
  every earlier run's draws are unchanged.
- **Where standing can change, it is checked once:** after handling an
  `AppendEntries` or an `InstallSnapshot`, `restand` compares it with its value
  before, and redraws only on a change.

## v1.10: observations carry what the monitor needs

`EntryAppended` and `EntryApplied` gained an optional membership, printed only
for a configuration entry.
- **Why:** the monitor rebuilds each applied entry and compares it with the
  final logs. Without the membership it could not tell two configuration
  entries apart, and would have to parse command text or trust the server.
- **Old output unchanged:** the extra field prints only when set, as the
  request did in v1.5.

## v1.11: a policy value instead of a longer constructor

A client gained three settings in v1.11 (its home server, its window, and a
third read mode), on top of a retry mode, a start tick, and a timeout.
`ClientPolicy` is a record that holds all six (ADR-0022).
- **Why a record:** the rules that tie the settings together live in its
  compact constructor. A home is required exactly for follower reads, and a
  window is at least 1. No client, lab setup, or scenario can build an
  inconsistent one.
- **Why `with` methods:** `ClientPolicy.of(mode, start, timeout)` gives a
  v1.5 client, and `withWindow`, `readingAt`, and `withReads` each change one
  aspect. The earlier constructors of `RaftClient` delegate to it, so every
  earlier caller compiles and behaves as before.

## v1.11: sessions became an object

Before v1.11, a server's sessions were a `TreeMap` inside `RaftNode`. Now they
are a `Sessions` object with `execute`, `load`, and `clear`.
- **Why:** the floor added a rule. A number below the floor counts as
  executed, and the session forgets it. Applying an entry, taking a snapshot,
  and loading one all need that rule. Kept in one class, it is written once
  and tested on its own (`RaftValuesTest`).
- **Package-private:** only `RaftNode` uses it, and a `Snapshot` carries its
  contents as plain maps, so it stays an implementation detail of the
  `consensus` package.

## v1.11: slots instead of one current operation

`RaftClient` used to hold one current operation in fields. It now keeps a map
from slot number to an `Outstanding` object: the operation, its sequence
number, its attempts, and where its last request went.
- **Why per-slot objects:** each operation in flight retries on its own, so
  each needs its own state and its own timer (`request-1`, `request-2`, …).
- **Compatibility:** a client with a window of 1 keeps the timer name
  `request` and sends no floor, so every earlier trace stays byte for byte.
- **The floor is derived, not stored:** a sorted set of writes without a
  success gives it as its first element when a write is sent.

## v1.11: one pending read for queries and followers' requests

The leader holds a follower's `ReadIndex` request in the same `PendingRead`
as its own `READ_INDEX` queries, with one extra field: the request it answers
for a follower.
- **Why not a separate class:** the leader does the same steps for both
  (wait for a commit in its term, run a probe round, collect confirmations),
  and only the last step differs. One object keeps the two paths from
  drifting apart.
- **The cost:** a nullable field and two `if` branches, in `answer` and in
  `refuse`. A sealed pair of records would remove the null at the price of
  duplicating the waiting logic. The branches are tested both ways
  (`ClientFeaturesTest`).
- **The follower's side is its own state:** a queue of reads that wait, the
  batch of the request outstanding, and the granted reads waiting to be
  applied. The `readindex` timer gives up a request that gets no answer.

## v1.11: the laboratory sees clients through a view

`ClientView` is a record in the read model: a client's read mode, home,
window, and each operation with its status and a read's answer.
- **Why a separate status enum:** the client reports an `Outcome` (waiting,
  outstanding, completed, abandoned) and keeps a read's answer apart. The view
  merges the two into what the laboratory shows. The UI still never holds a
  simulation object.
- **The view checks itself:** only a completed read can carry an answer, and
  a home goes with follower reads only, as in `ClientPolicy`.

## v1.12: two kinds of session behind one `execute`

`Sessions` now keeps two maps: implicit sessions by client node, as since
v1.5, and registered sessions by the index of their registration entry
(ADR-0023).
- **Composition for the shared rule:** both kinds deduplicate the same way
  (numbers executed, and a floor). A small private `Numbers` class holds that
  rule once; a registered session *has* a `Numbers`, plus its client and its
  last activity. No subclass: a registered session is not a kind of number
  set.
- **One entry point:** `execute(request, time)` looks at the request's session
  and dispatches. `RaftNode.apply` does not need to know which kind it is.
- **Immutable copies out:** a snapshot gets `RegisteredSession` records, so the
  mutable classes stay private to `Sessions`.

## v1.12: a verdict, not a boolean

`execute` used to answer "does it run?" with a boolean. With expiry there are
three answers: it runs, it is a duplicate, or its session has no record. An
enum `Sessions.Verdict` names them.
- **Why:** a boolean would need a second channel for "expired", and every
  caller would have to remember to check it. A `switch` or a comparison on the
  verdict reads as the rule it applies.
- **The observation keeps two flags** (`duplicate`, `expired`), not the enum.
  Each prints only when set, so every earlier trace stays byte for byte; the
  record's compact constructor forbids both at once.

## v1.12: optional fields that print only when set

`RequestId` gained a session, `LogEntry` and `EntryApplied` a time,
`ClientReply` an expiry flag, `Snapshot` its registered sessions, and
`RaftConfig` and `ClusterShape` a timeout.
- **The same pattern as the floor (v1.11) and the membership (v1.10):** a new
  record component, the old constructors kept as delegating constructors, and
  a `toString` that adds the field only when it is not the default. Old call
  sites compile unchanged, and old fixtures do not move.
- **The validation stays in the record:** a registration entry must carry a
  request in no session, a keep-alive one in a session; a session below its
  floor or an entry time below 0 cannot be built.

## v1.12: the client's session as a few fields, not a class

A registering client has a session, a registration in flight (its number,
target, and attempts), a keep-alive in flight, and a stopped flag.
- **Why fields, not a state object:** each piece changes on a different event
  (a reply, a timer, an expiry), and `working()` combines them in one
  predicate that decides whether operations may start. A separate state class
  would need most of the client's other fields too.
- **Old numbers lose meaning together:** on an expiry the client clears its
  unanswered numbers and cancels its timers in one place, and an answer about
  a number below the new session's first is ignored.

## v1.12: time in the log, not in the server

Expiry reads the time of the entry being applied, never a server's clock.
- **Why:** every server applies the same entries in the same order, so it
  expires the same sessions at the same index: the state machine stays
  deterministic, as §6.3 requires. The monitor checks exactly that.
- **The consequence the experiment showed:** time moves only when something is
  appended. A quiet cluster expires nothing, and a busy one can expire a
  client whose keep-alives went astray (EXP-0027).

## v1.13: a clock the node reads but cannot set

Each node has a `NodeClock` (ADR-0024): a rate, and the reading and true tick
at its last change of rate.
- **Package-private in `network`:** a node sees its clock only through
  `NodeContext.now()`. Only scenario control (`scheduleClockRate`) changes a
  rate, and the change is a traced fault like a crash. A Raft server cannot
  adjust its own clock, just as it cannot heal a partition.
- **Mutable, not a record:** a change of rate moves the anchor. The class is
  small and checks its own invariants: a rate from 1 to 4000, and no reading
  before the last change.
- **Two conversions, one place:** `reading(tick)` (true tick to the node's
  reading, rounded down) and `tickAt(due, now)` (the first true tick at which
  the reading reaches `due`, rounded up). The network never does the
  arithmetic itself.

## v1.13: timers that remember the reading they are due at

A pending timer was a generation number; it is now a `PendingTimer(generation,
due)` record, `due` in the node's own ticks.
- **Why:** when a clock changes rate, a timer must still fire when the node's
  reading reaches the same value. Keeping the due reading lets the network
  re-time every pending timer by scheduling a new generation; the old event
  still fires and is ignored, as a cancelled timer always was (ADR-0008).
- **Exact clocks change nothing:** at rate 1000 the due reading is the due
  tick, and the same rate set again is not a change, so no timer moves.

## v1.13: the lease as a few fields beside the read rounds

A leader's lease is four fields in `RaftNode`: the start of each round it may
still need, the newest round each peer echoed, the end of the lease, and
whether it gave the lease up.
- **Why not a `Lease` class:** the lease shares the probe round counter with
  ReadIndex (ADR-0018) and counts its majority over the server's current
  membership (ADR-0021). A separate class would need both handed in on every
  call. The same reasoning kept v1.12's client session as fields.
- **Each rule in one place:** becoming leader clears the four fields, so no
  leadership inherits an earlier one's rounds, echoes, or surrender; and
  `leaseEnd()` answers 0 for a server that does not lead or gave its lease up,
  so `holdsLease` only compares the clock with it.
- **Why not clear on stepping down too:** the first draft cleared the lease on
  stepping down, on recovering, and on a transfer as well, and guarded the
  extension. The mutation probe showed each of those copies could be removed
  without any test noticing, because the others did the same work. The draft
  kept them as "defensive" code; one rule in one place is easier to defend.
- **A leader that gives the lease up keeps it given up** until its term ends,
  so a later echo cannot undo a transfer.

## v1.13: a read mode that falls back, not a second read path

`ReadMode.LEASE` is a fourth value of the enum, not a new kind of query.
- **One `serve` method** decides per read: a `LEASE` query under a lease is
  answered at once; every other query, including a `LEASE` query without a
  lease, waits for a round exactly as a `READ_INDEX` query does.
- **The answer says which:** `QueryReply.answerUnderLease` and the observation
  carry a `lease` flag, printed only when true, and `QueryAnswered` refuses the
  flag in any other mode. The metrics count both outcomes from the trace.

## v1.13: the configuration refuses an unsafe lease

`RaftConfig` rejects a lease bound below 1000, and a lease bound without the
vote lease or PreVote.
- **Why fail at construction:** a lease without a vote rule can return stale
  data even with exact clocks (ADR-0024, Alternatives). Rejecting the
  combination where it is built means no scenario, plan, or lab script can run
  it by accident, and the message says what is missing.
- **The same optional-field pattern** as earlier versions: a ninth component,
  the old eight-argument constructor kept, `withLeaseBound`, and every other
  `with*` keeping the bound. `Snapshot` gained its last entry's time the same
  way.

## v1.14: a second measure beside the first, not a changed one

`available` (ADR-0014) sees partitions, not loss. v1.14 adds `confirmed`
beside it (ADR-0025) rather than changing it.
- **Why a new enum value:** `Series.CONFIRMED` is chosen in a plan like any
  other series, and every committed timeline, series table, and chart keeps
  its meaning. The two can be compared run by run, which is EXP-0029's whole
  question.
- **A metric that only some plans report:** `TimeMetric.reported(series)`
  returns the time metrics a plan's tables carry. `unconfirmed_ticks` appears
  only with `series confirmed`, so the runner, the summary, and every
  committed timeline table agree on their columns without a special case in
  each.
- **What the timeline remembers, per node:** a map from sender to the last
  tick it heard from it in the node's current term. It is cleared on a new
  term and on a crash, so nothing heard in one leadership confirms another.
- **The window is explicit:** `Timeline.of(run)` reads it from
  `RaftCluster.config()`, and the trace-based overloads take it as an
  argument instead of assuming a timing. A hidden default would have tied a
  measure to one configuration.

## v1.15: a recorded line names who was asked

`transfer NODE TARGET` (ADR-0019) set the pattern; `add NODE SERVER` and
`remove NODE SERVER` follow it (ADR-0026).
- **Why name the recipient:** a script is a record of inputs, and the same
  input to the same server replays to the same trace whatever happens. A line
  meaning "whoever leads" would need a rule for ticks with no leader, and a
  replay could hand the change to another server than the window did.
- **Two records, not one with a flag:** `AddServer` and `RemoveServer` mirror
  the consensus inputs of the same names, so the session maps each to one
  input. The exhaustive switch over the sealed `LabAction` made the compiler
  find every place that had to learn them: the script's list of named nodes,
  the session, and a test's rewind.
- **A component with a compatibility constructor:** `LabSetup` gained
  `spares` as its eighth component. The seven-argument constructor stays and
  means no spares, so every earlier caller and script is unchanged. Every
  `with...` copy passes the spares on, and a test checks each.
- **The view decides "outside", the canvas only draws it:**
  `ClusterView.outsideMembership` compares a server with the leader's own
  membership, or the committed one when no server leads. The window asks the
  read model and never reads Raft state (ADR-0010).

## v1.16: one more list, not a state machine or a subclass

A batching leader (ADR-0027) keeps the reads that wait for the next round in
`awaitingRound`, a third `List<PendingRead>` beside `awaitingCommit` and
`awaitingConfirmation`.
- **Where a read is, is its state:** waiting for the term's first commit,
  for its round's echoes, or for a round at all. Each list is filled when a
  read reaches that stage and emptied when it leaves it; `stepDown` refuses
  all three, in that order, and `onRecover` clears them. An explicit state
  field on `PendingRead` would need every path to set it and every loop to
  filter by it.
- **No subclass of `RaftNode`:** a batching leader is the same server with
  one more rule, and a subclass would split the read path across two classes
  for one `if`. `probeOrQueue` holds the whole rule in one method, and the
  drain is four lines at the end of `confirmReads`.
- **An `ArrayList`, in arrival order:** the queue is drained in one piece, so
  answers keep the order in which reads arrived, and the trace is the same on
  every run.
- **The read index moved, not copied:** it is now fixed in `serve`, for both
  modes. Off, `serve` runs right before `startProbe`, so the operations and
  their order are those of v1.15 and every fixture is unchanged.

## v1.16: a configuration flag, not a policy object

`RaftConfig.batchReads` is a tenth component, like `leaseBound` in v1.13.
- **Why not a `ReadPolicy` value:** batching has one setting, on or off, and
  no parameter. A policy object would add a type and an indirection for a
  boolean, and every scenario already builds its server from a `RaftConfig`.
- **The same optional-field pattern:** the nine-argument constructor stays
  and means off; `withBatchReads` copies; every other `with*` keeps the flag.
  `ClusterShape.applyTo` builds a new `RaftConfig` itself, so it had to learn
  the flag too, or a plan's cluster line would have dropped it without an
  error. `ReadBatchTest` T11 and `ClusterShapeTest` check both.
- **Named last:** `-batchreads` comes after the configuration's other
  suffixes, because it is a configuration flag like `-leaseB`, while a
  scenario's own parameter (a mode, a window) is part of its base name.

## v1.17: the client's choice travels in its requests

FIFO client order (ADR-0028) is a client option, not a server one.
- **A policy component and a request field, not a server flag:**
  `ClientPolicy.fifo` decides what the client sends, and `ClientRequest.after`
  carries it. A leader acts only on a request that names a write, so a server
  needs no configuration and every earlier run is unchanged. A `RaftConfig`
  flag would have doubled the catalog without adding behavior. The policy
  refuses FIFO order outside exactly-once, where a retry keeps its number.
- **A value that knows its predecessor:** `RequestId.predecessor()` turns
  `after` into the identity of the write before, in the same session, and
  `identity()` (formerly `withoutFloor()`) drops what may differ between
  copies: the floor and `after`. The leader's map, its log scan, and the
  monitor compare identities, so two copies of one write are one request.
  `compareTo` orders by `after` last, so it stays consistent with `equals`.
- **A held-write record keyed by what it waits for:** `RaftNode` keeps
  `TreeMap<RequestId, HeldWrite>` keyed by the predecessor's identity. A newer
  copy replaces an older one by `put`; appending a request releases the chain
  behind it with `remove`, one key at a time; a sorted map gives refusals a
  fixed order. The record is private: nothing outside the leader sees it, and
  the laboratory shows a hold only as a `RequestHeld` note.
- **A question for the sessions, not their internals:** `Sessions.done`
  answers whether the state machine ran a request or it lies below its
  session's floor, so the leader does not reach into the session records.
- **One guard, gated on the option:** the client ignores a success from
  before its current session only with FIFO order, so a client without it
  behaves exactly as before; a twin test pins both.

## v1.18: the owner names the clocks that drift

Seeded drift (ADR-0029) is a property of the conditions; which clocks it
applies to is a decision of whoever builds the network.
- **A method that names its clocks, not a network flag:**
  `SimulatedNetwork.driftClocks(nodes)` draws a rate for the nodes it is
  given, once and before the start. The network does not know which nodes
  are clients; `RaftCluster` does, and names its servers only. A flag in
  `NetworkConditions` that drifted every node would have drifted the clients
  too, whose readings date reads for the monitor.
- **Rates applied directly, not scheduled:** the drawn rates are set and
  traced before the start instead of as events at t=0, so the scheduler's
  event count and the order of every t=0 event stay as they were.
- **`OptionalInt` in `Variation`, as in `ClusterShape`:** a conditions line
  that names no drift is not the same as one that names 0 (no `drift`
  column), and the plan's rule is all lines or none, like a cluster's
  latency. A three-argument constructor keeps every earlier call.
- **An enum for the fault's target:** `DriftScenario.Clock` (`LEADER`,
  `FOLLOWERS`) with `label()` and `parse()`, like `ReadMode` and the session
  policy's choices, instead of a boolean whose meaning a reader must look
  up.
- **The fault scales the clock it finds:** RATE/1000 of the current rate, so
  RATE 1000 still means "no fault" under drift and every run with exact
  clocks is unchanged. An absolute rate would have erased the drawn rate at
  the cut.
- **Measured from the trace, not from the nodes:** `RunMetrics.clocks`
  replays the `ClockChanged` lines and the observed states, so the overlap
  is judged by an observer that sees every server at once, as the monitor
  judges stale reads.

## v1.19: the state machine says what a registration did

Sessions, continued (ADR-0030) adds one rule for copies and one for a bound,
both decided where the sessions live.
- **A method that returns what applying a registration did:**
  `Sessions.register` returns a `Sessions.Registration` record, the session
  it names and the sessions it evicted first, and `RaftNode.apply` turns it
  into observations and the answer. The alternative, flags in `RaftNode`
  (was it a copy, whom did it evict), would have split one decision across
  two classes; the record keeps it in `Sessions`, which already owns
  expiry.
- **The state machine decides copies, not the leader:** copies of one
  registration can be appended by different leaders at different indexes,
  and a recovered server rebuilds its sessions from the snapshot and the
  log. Only a decision made at apply time is the same on every server. A
  leader-side check (as ADR-0028's leader holds a write) would be a second
  path for one rule and could not catch a copy that arrives before the first
  entry is applied.
- **One policy flag for two client rules:** `SessionPolicy.retried` gives
  both the same-number registration and the retried keep-alive, since both
  are "the session's own requests retried like an exactly-once write". A
  two-argument constructor and `withRetries` keep every earlier policy. The
  cost, stated in the ADR: the experiment cannot separate the two effects.
- **Recency by index, not by time:** each registered session keeps the index
  of its latest applied entry. Indexes exist without a session timeout and
  never tie, so the bound needs no clock, and drift changes evictions only
  through timing.
- **A boolean on `SessionExpired`, not a new observation:** an eviction is a
  removal like an expiry, checked by the same per-index rule; the monitor
  compares the kind of each removal too. The three-argument constructor and
  a `toString` that prints `evicted=true` only when set keep every earlier
  trace.
- **Refused where no client registers:** `maxsessions=N` bounds registered
  sessions only, so on a demo whose clients do not register, in a lab
  without clients or a timeout, or in a plan where no scenario registers, it
  would do nothing. Each refuses it with a message (CLAUDE.md: fail
  explicitly on invalid state), as `fifo=on` without clients is refused.
- **A measurement on the node, not state:** `RaftNode.peakSessions` survives
  crashes and snapshot loads, like the counters a metric reads, and is never
  read by the protocol.

## v1.20: a third measure beside the first two

`available` sees partitions and `confirmed` sees replies; neither says a
command committed. v1.20 adds `committing` (ADR-0031) beside them, the way
v1.14 added `confirmed`: a new `Series` value, two new `TimeMetric` values,
and one more field in the timeline's private `NodeState`.
- **Own-term applies, not first applications or acknowledgements:** a
  leader applies an entry of its own term exactly when it commits it, and
  the trace already records every apply with its term and command, so the
  timeline needs no new observation. "The first application of an index
  anywhere" would keep the series at 1 for a window after the leader
  crashed; a client's completion would count a commit whose answer was lost
  as a stall; and counting entries of earlier terms would make a new leader
  "committing" before any write of its own committed. Own-term only also
  makes the relation to `confirmed` provable (ADR-0031, item 2).
- **A rule the measure leans on, pinned by a test:** the series is correct
  only while a server applies what it commits in the same handler.
  `RaftClusterTest.everyServerAppliesWhatItCommitsByTheEndOfEachTick` checks
  that coupling, so a later change that defers applying fails in
  `consensus`, not silently in a measurement.
- **Which entries count is one private method:** `Timeline.isClientCommand`
  reuses `RaftNode.serverMade` (the no-op, configuration entries,
  registrations) and adds the keep-alive. Duplicates and expired-session
  requests count, because the entry committed.
- **The same pattern as `confirmed`:** `TimeMetric.reported(series)` gains
  one switch case, so the two stall metrics appear only in plans that name
  `series committing`, and every committed timeline table keeps its
  columns.
- **Load as data, not code:** the writers are lab scripts (ADR-0022's
  `command` lines), which the experiment runner already replays with each
  run's seed and conditions (ADR-0011). A plan directive for load, or a new
  scenario class that hands writes straight to the leader, would have been
  code for what eight short data files say, and the second would have
  skipped the client's path, which is part of whether a command commits.

## v1.21: a membership with two halves, not a second type

Joint consensus (ADR-0032; Ongaro 2014, §4.3) needs a configuration that is
two sets at once, C_old,new, whose every majority is a majority of each.
- **Two halves in one record:** `Membership` keeps an `incoming` set and an
  `outgoing` set that is empty for a simple configuration. A separate
  `JointMembership` type (or an interface with two implementations) would
  have forced every caller to ask which kind it holds. With one record,
  `isMajority`, `contains`, and `members()` answer for both kinds, and every
  majority in `RaftNode` (votes, pre-votes, commitment, CheckQuorum,
  ReadIndex confirmations, the lease) already goes through `isMajority`: the
  counterpart of the "about six comparisons" the dissertation says it changed
  (p. 45). The compact constructor refuses a joint configuration with an
  empty or identical incoming half, so an invalid one cannot exist.
- **The price of one method carrying the rule:** a call site that stopped
  calling it would break safety silently. So each call site has a test that
  fails when it counts C_new alone (J1, J2b, J11), and the mutation probe
  checks each one.
- **Transitions are a method of the value:** `mayChangeTo` says which entry
  may follow which (one server apart, into a joint configuration that leaves
  this one, or out of it to its incoming half). The monitor calls it instead
  of keeping its own copy of the rule.
- **Opt-in by input, not by a flag:** `JointChange` and `CatchUp` are new
  inputs beside `AddServer` and `RemoveServer`; no `RaftConfig` field and no
  command-line option. An input cannot change an old run, so every earlier
  trace stays as it was, and a flag that turned the single-server inputs
  into joint changes would still have needed a new input for a change of
  several servers. `MembershipChange` drops `server()`, which a joint change
  does not have; callers that need the servers switch over the sealed type.
- **A catch-up ahead is as volatile as the catch-up inside a change:** a set
  of servers in the leader's volatile state, cleared on a step-down and on a
  recovery, like ADR-0021's learner. Durable learners would survive a leader
  change but need a third set in every configuration and entries of their
  own; the experiment measures what the volatile version costs.

## v1.22: a separate request, and a choice made once

An automatic transfer (ADR-0033; Ongaro 2014, §3.10) lets the leader choose
its target among the members it heard from lately.
- **A separate input and refusal rather than a nullable target:**
  `AutoTransfer()` and `AutoTransferRejected(reason)` sit beside
  `TransferLeadership(target)` and `TransferRejected(target, reason)`. A null
  target in `TransferLeadership` would have meant "choose", and every reader of
  the record would have had to know it; a refusal would have needed a target it
  does not have. With two records nothing existing changes, so no trace or
  fixture changes, and the refusal has its own `Reason` enum (`NOT_LEADER`,
  `BUSY`, `NO_TARGET`), as `CatchUpRejected` has.
- **The choice is made once, then the named transfer runs:**
  `startAutoTransfer` chooses and calls `startTransfer` with the choice, so
  steps 1 to 3, the abort, the hint, the lease, and held writes have one
  implementation. The busy rule is one private method, `transferBusy()`, used
  by both requests, so the two cannot drift apart. A transferring leader
  appends nothing, so the chosen member's lead can only hold; choosing again
  could win at most one round trip and would need a way to report a changed
  target.
- **The match index, not the next index:** the match index is what a member
  has said it stores; the next index is the leader's guess, equal for every
  member at the start of a leadership (hashicorp/raft ranks by it; A1's
  second part shows the difference).
- **What "heard from lately" costs in state:** a `TreeMap` of each member's
  latest reply time and the tick of the election, both volatile and reset
  when the server becomes leader, read only by the choice. Deterministic
  iteration: the membership's `TreeSet` from the member after the leader,
  wrapping around.
- **The inspector, not the toolbar:** the toolbar is full at 1440 pixels, so
  Transfer (auto) is a control row in the inspector, below Add to cluster and
  Remove from cluster; it needs no selection.

## v1.23: a default method for sizes, and a private record for a transfer

Message sizes, a bandwidth, snapshots in chunks, and an anchored
`AppendEntries` (ADR-0034; Ongaro 2014, Figure 5.3 and §5.1).
- **A default interface method instead of a size table:** a link's bandwidth
  needs each message's size, and `network` may not know Raft's messages.
  `MessageBody.payload()` answers 0, and `AppendEntries` and `InstallSnapshot`
  override it. A table from message class to size would live in `network` and
  name `consensus` types, reversing the dependency; a size passed with each send
  would make every caller compute it. Polymorphism keeps the knowledge with the
  record that has it.
- **Two constructors, so old code reads the same:** `InstallSnapshot(term,
  snapshot)` is `(term, snapshot, 0, true)`, its `toString` prints the offset and
  the flag only for a chunk, and `NetworkConditions`, `RaftConfig`, and
  `ClusterShape` keep their old constructors. No existing call changed, and no
  trace or fixture changed with the options off.
- **A private record for a transfer:** `ChunkedTransfer(snapshot, offset)` is a
  leader's per-peer state, read and replaced in one class, so it is a private
  nested record in `RaftNode`, replaced on every change rather than mutated, in
  a `TreeMap` beside `nextIndex`. The follower's part is one nullable
  `Snapshot` field, because a follower holds at most one.
- **`Snapshot` assembles itself:** `slice` and `append` are methods of the
  value they work on, and `append` refuses another header or a record already
  held, so a broken assembly fails loudly instead of installing a wrong state.
- **A high-water mark, not the offset, for a learner's progress:** the offset
  moves back when a follower loses its part, so "the offset grew" would count
  the same records again; a separate `TreeMap` of the most records each peer
  has said it holds, cleared when its match index grows, makes progress
  monotone (the plan audit's m2).
- **`AppliedState` for the final-state check:** a public value record built by
  the node, not a `Snapshot` (which needs an index and a term of at least 1,
  which a server that applied nothing lacks), and not the keys alone, which let
  a mutant that dropped a session's record through.

## v1.24: a value record with two factories, and two predicates on an enum

- **`Mesh` is a value record with one validation and two factories.**
  `uniform(latency)` and `placed(latency, regions, far)` name the two ways to
  build one; the compact constructor holds the rules both share (letters only,
  far at least the latency, far equal to it without regions). `topology` returns
  `Topology.fullMesh` itself for a uniform mesh, so the old construction is not
  copied but called, and no earlier run can change.
- **`Optional` fields in `ClusterShape`, an empty string in `LabSetup`:** a
  cluster line may omit any field, so `ClusterShape` holds `Optional<String>
  regions` and `OptionalLong far` like its other optional fields; a lab setup
  always has links, so `LabSetup` mirrors `Mesh`'s own form (empty letters, far
  equal to the latency) and hands out `mesh()`.
- **Withers keep every component.** A record with many components is easy to
  rebuild with an older, shorter constructor that silently drops the new ones
  (the plan audit's m8); every wither of `ClusterShape` and `LabSetup` calls
  the canonical constructor, and a test passes a placed shape and a placed
  setup through each of them.
- **Two predicates instead of mode lists:** `ReadMode.linearizable()` and
  `readsAtHome()` say what the monitor and the client need to know about a
  mode, so `RaftInvariants`, `RaftClient`, `ClientPolicy`, `ClientView`, and
  `LabSetup` ask the enum instead of comparing with one or two constants. For
  the four old modes they answer exactly what the old comparisons did.
- **One branch, first:** a serializable query is answered at the top of
  `RaftNode`'s query handler and returns, so it cannot reach the read queues,
  the lease, or the transfer rules; nothing else in `RaftNode` changed.

## v1.25: an optional component that prints only when present

- **`OptionalLong seen` with a custom `toString`.** `ClientQuery` was a plain
  record whose generated `toString` every trace prints; adding a component
  would have changed every trace line with a query. Its `toString` now writes
  the old form by hand and appends `, seen=N` only when present, as
  `ClientRequest`, `RequestId`, and `ClientReply` already did for their optional
  fields. Empty means "this client does not track"; present, even as 0, means
  it does, so the server and the monitor can tell the two apart.
- **The log keeps the value, `identity()` drops it.** `RequestId.seen` is
  copy-specific, like the floor and the predecessor: two copies of one request
  may carry different values. Deduplication, held writes, and the monitor
  compare identities (or client, session, and number), so a second copy is
  still a duplicate; `compareTo` orders `seen` last, empty first, so no earlier
  comparison changes. The value, not a flag, is kept so that each applied entry
  shows in the trace that the write landed above what its client had seen.
- **A delegating constructor per older shape, and every wither on the
  canonical one.** `ClientPolicy` keeps its eight-component constructor and
  `LabSetup` its eleven-component one, each delegating with `false`; every
  wither calls the canonical constructor, so none drops `seen` (ADR-0035's
  lesson). A test passes a tracking policy and a tracking lab setup through
  every wither, and the probe has one mutant per wither.
- **A held serializable read reuses an existing list.** `readsToApply` already
  held follower reads waiting for this server to apply their read index; a held
  serializable query is the same shape (a client, a query, an index to reach)
  and is answered by the same method, so no new list, timer, or recovery code
  was needed. Its hint differs: a serializable answer names `hint()`, a follower
  read its leader.
- **One record of what a client had seen per query.** `Reads.Before` is taken
  when the query is sent and looked up when its answer arrives, through the
  delivered reply, so a read answered by an earlier attempt is judged by what
  that attempt promised.

## v1.26: a canvas that owns its component, spans, and one nullable field

- **Composition again.** `TimeAxisCanvas` owns its Swing component, as
  `ClusterCanvas` does, instead of extending `JComponent`: the panel asks it for
  `component()`, and its drawing, zoom, and pixel geometry are package-private
  methods the tests call directly. The component is an anonymous class that
  only paints. The cap of ten lanes is the panel's layout decision, so it sits
  in the panel: an anonymous scroll pane whose preferred height stops at ten
  lanes. A first version made the canvas's component a named `Scrollable`
  subclass, which needed `@SuppressWarnings("serial")`; the anonymous pane keeps
  the v0.5 rule that no named class extends a Swing component.
- **Spans rather than per-tick arrays.** The experiment timeline keeps a value
  per tick; the axis keeps maximal runs of ticks with one status and term
  (`Span`), which map to rectangles, are linear in changes rather than ticks,
  and still answer "what at tick t". It repeats `Timeline`'s end-of-tick rule
  in a private builder rather than bending `Timeline`, which measures series.
- **An immutable record of nested records.** `TimeAxis` is built once per
  refresh from the trace and the actions and never changes; the canvas and the
  readout read it. A closed list of mark kinds is an enum, and the mapping from
  notes is one `switch` over the observation types with a `default` of none.
- **The recording ahead as one nullable field with one invariant.**
  `LabController.ahead` is null, or a run whose beginning is the session (same
  setup, the session's actions first, the rest later than now, a later last
  tick). Every operation keeps it: a click back sets it, a step or click ahead
  follows it and drops it at its end, an applied control, Rewind 10, and Reset
  drop it. A separate "history" class would have duplicated the session; a list
  of sessions would have invited stale copies.
- **`follow` as the one way forward along a script.** `replay` became
  `follow` from tick 0 with the same calls in the same order, so the click
  forward, a step along the recording, and a headless replay share one method,
  and its refusals check read state only, before anything changes.
- **A check that drives the real controller.** `AxisCheck` builds a
  `LabController` over a finished run and clicks it, instead of calling the
  session methods a click calls, so EXP-0041's way back measures the class the
  window uses. Its comparisons take the runs they compare as arguments, so a
  test can hand them a different run and see them count it.

## v1.27: a collaborator for the disk, a decorator for the gate, and a sealed set of writes

- **The disk as a collaborator, not a subclass.** `RaftNode` keeps its term,
  vote, log, and snapshot as before and owns a package-private `Disk` (null
  without one) that holds the image a crash would leave and the writes not yet
  synced. A "durable node" subclass, or a node whose fields lived on the disk,
  would have changed every read of the term or the log; with a collaborator the
  in-memory fields stay the single source of truth for behavior, and the disk
  only answers "what would a crash leave".
- **`Write` as a sealed interface of records.** A term with its vote, an append,
  a truncation, and a snapshot are four records under `sealed interface Write`;
  `Image.after` replays them with one exhaustive `switch`, so a fifth kind of
  write cannot be added without the replay handling it (the compiler refuses a
  missing case). The records are values: a crash keeps a prefix of a list of
  them, and a test builds them by hand.
- **A check that a change was written.** Every sync replays the pending writes
  on the last image and compares the result with an `Image` of the fields in
  memory; a change made without a write fails there, explicitly, instead of
  surfacing later as a lost write that was never lost. This is why seven write
  sites can each be pinned by a test.
- **The gate as a decorator of `NodeContext`.** Holding a server's sends while
  its disk is dirty could have been a check at every `send` call (some hundred
  of them). Instead each callback wraps its context in a private `Gate` that
  delegates every method and diverts `send` to an outbox while the disk is
  dirty; the sync flushes the outbox through the plain context. Without a disk,
  or answering early, the callback gets the network's context itself, so the
  old paths are untouched.
- **A narrow exception type for the states Raft rules out.** The plan audit
  showed that catching every `RuntimeException` under `persist=later` would turn
  defects into counted halts. `ImpossibleState`, a package-private subclass of
  `IllegalStateException` with one constructor, is thrown at exactly two checks;
  `guarded` catches only it, and only answering early. Elsewhere it is still an
  `IllegalStateException`, so the run fails as before.
- **Randomness behind the network's interface.** The tear's draw goes through
  `NodeContext.drawDisk`, a fourth keyed stream the network owns and counts,
  rather than a generator in `RaftNode`: ADR-0007's rule of one stream per
  consumer, and the footer's draw count, stay true.

## v1.28: a sealed record of calls, a setup record, a reader object, and a function for saving

- **`Control` as a sealed interface of records.** A run to a tick and the six
  controls are seven records under `sealed interface Control`. The network keeps
  them in a `List` in call order; a run file writes each with one exhaustive
  `switch`, and the replay gives each back with another, so a new kind of
  control does not compile until both handle it. The records are values: a test
  compares a whole list of calls with `equals`.
- **`ClusterSetup` as data, captured, not reconstructed.** `RaftCluster` builds
  the record in its constructor from what it was given, before the start, and
  `RaftCluster.of(setup)` calls the same private constructor. A second way to
  build a cluster, kept beside the first, could drift from it; one constructor
  and one record cannot. `LabSession` now builds through it too, so the
  laboratory and a replay build one way.
- **`RunFile` as a value record with a private reader class.** Writing is a
  method of the record (`format`), reading a static factory (`parse`) that hands
  the lines to a private `Reader` holding the position, so every refusal can
  name its line without a mutable field on the record. The record's constructor
  checks the invariants every file must keep (the given-tick rule, merged runs,
  the end, the trace against its SHA-256), whoever builds it.
- **A function for saving.** `ui` may not do file I/O (ADR-0010), so
  `LabController` gets a `Function<LabSession, String>` that `app` makes
  (`ChronosApplication.runSaver`): the controller decides which run to save, the
  function writes it and says where. A test passes a function that records what
  it was given, or throws, without a file.

## A correction before v1.28: a layout manager, not a component subclass

- **`ToolbarLayout` implements `java.awt.LayoutManager`.** The toolbar's last
  button was hidden once the clock label grew, because `FlowLayout` wraps a row
  but reports one row's height. The fix is a strategy object the toolbar's
  `JPanel` is given, not a subclass of `JPanel` or `FlowLayout`: the v0.5 rule
  keeps Swing classes as fields and collaborators, and a layout manager is
  exactly the interface Swing asks for. It places components where a
  left-aligned `FlowLayout` does (a test compares the two), so only the
  reported height changes.

[SOLID reasoning](study-plan.md): single responsibility and dependency inversion are
useful review lenses, not reasons to create unused layers. See [ADRs](../05-decisions/index.md).

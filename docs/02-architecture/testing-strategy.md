---
title: "Testing and evidence strategy"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-10
tags: [chronos]
---

# Testing and evidence strategy

Test observable contracts, not private implementation details. The explicit standard-Java test runner executes
headlessly through `java tools/Chronos.java test`. Checks always execute without `-ea`. Test methods use fixed inputs and no sleep assertions.

## Foundation checks

- Time and ordering: out-of-order enqueue, equal-time FIFO, nested same-tick enqueue,
  one-event stepping, and empty queue behavior.
- Validation: negative ticks, past scheduling, null inputs, and invalid event budgets.
- Failure containment: callback failure propagation/freeze (including an undeclared
  checked exception) and recursive advancement.
- Termination control: self-rescheduling zero-time loop stopped at an event budget;
  a finite queue shows exactly `maxEvents` events run before the stop.
- Reproducibility: repeated scenario traces and a repeated console demo.
- Numeric edges: tick comparison up to `Long.MAX_VALUE` without overflow.

Tests register their cases explicitly through `cases()`. The
[runner](../../src/test/java/chronos/testing/TestRunner.java) reports each pass/failure
and exits nonzero on failure or zero registered tests. The small
[check helper](../../src/test/java/chronos/testing/TestSupport.java) uses explicit
`AssertionError` checks, exception type checks, and identity checks. It does not
depend on the JVM assertion flag or a testing library.

Tests live in [scheduler tests](../../src/test/java/chronos/simulation/DeterministicSchedulerTest.java)
and [time tests](../../src/test/java/chronos/core/SimTimeTest.java). See
[verification evidence](../01-project/verification.md) for actual executions.

## Network checks (v0.2, implemented)

Tests in `NodeIdTest`, `NetworkValuesTest`, `TopologyTest`, `TraceFormatTest`,
`SimulatedNetworkTest`, and `FloodScenarioTest` cover proposal items A1–A19:
- value validation;
- sorted, defensively copied topology;
- delivery exactly once at `sentAt + latency`;
- per-link and cross-sender same-tick order;
- sent-then-dropped for missing links;
- explicit failure for invalid sends;
- conservation (every send has one outcome) and causality;
- callback-scoped contexts and failure freeze;
- event budget on endless ping-pong;
- immutable snapshots and repeatable traces.

`verify` compares the packaged flood demo with a fixture predicted by hand (A20).
[EXP-0006](../06-experiments/EXP-0006-network-mutation-probe.md) records the
mutation probe (A21).

## Seeded-variability checks (v0.2.1, implemented)

`SplitMix64Test` and `SeededNetworkTest` cover:
- published reference outputs;
- bounded-draw range and rough uniformity;
- rejection sampling for a huge bound;
- keyed-stream independence;
- `FIXED` making zero draws;
- jitter bounds, loss extremes, loss rate, and the draw count;
- seed sensitivity, cross-link independence, and same-link reordering;
- same-tick send order.

Two techniques are worth reusing:
- **Independent oracle.** `outcomesMatchAnIndependentReplayOfTheDrawRules`
  re-implements the written ADR rules in the test and compares every outcome.
- **Forced boundary.** The loss threshold is set to an actual draw, so `<` versus
  `<=` is detectable.

The seeded packaged demo is a recorded **golden master**: it detects change but
does not explain it. Details are in
[EXP-0007](../06-experiments/EXP-0007-seeded-variability.md).

## Election checks (v0.3, implemented)

- **Engine:** horizon runs; timer supersede, cancel, and periodic restart; stale
  firings are not traced; per-node streams; observation order; crash effects.
- **Raft, scripted peers** (`RaftNodeTest`): one real node faces hand-written
  messages, so each Figure 2 rule is tested alone:
  - one vote per term, stale terms, and the log-freshness rule;
  - step-down for a same-term leader or a higher term;
  - stale and duplicate votes;
  - majorities in odd **and even** clusters;
  - foreign bodies and non-members.
- **Raft, cluster runs** (`RaftClusterTest`): a stable leader over 10 seeds; split
  votes found by searching seeds, then resolved; safety under loss, jitter, and
  two crashes over 25 seeds.
- **Monitor** (`RaftValuesTest`): fabricated traces with exactly one violation
  each. A monitor that never reports anything proves nothing, so this shows it
  can fail.

Lesson from [EXP-0008](../06-experiments/EXP-0008-raft-elections.md): a majority
rule written with `>=` behaves correctly for 3 and 5 nodes and only fails for even
sizes. Choose test sizes that make off-by-one rules visible.

## Replication checks (v0.4, implemented)

- **Network faults** (`FaultsAndInputsTest`): recovery restarts a node and resumes
  delivery; partitions drop messages at delivery time and healing restores them;
  inputs reach live nodes and are traced, but not delivered, for down nodes; fault
  control is validated.
- **Raft, scripted peers** (`RaftNodeTest`), one rule per test:
  - the consistency check (gap, term mismatch);
  - conflict truncation that keeps matching entries, even when an older message
    arrives late;
  - follower commit bounded by the last entry the message vouches for;
  - refusal to truncate a committed entry;
  - the current-term commit rule through the no-op, including a stale-term
    acknowledgement that must not count;
  - back-off by one, never below `matchIndex + 1`;
  - batches of at most 16 entries, continued after each reply;
  - visible rejection by non-leaders;
  - recovery that keeps durable state and rebuilds the state machine.
- **Raft, cluster runs** (`RaftClusterTest`):
  - replication to every node over 5 seeds;
  - a recovered follower catching up;
  - a minority-side leader that cannot commit and is overwritten after healing
    (10 seeds);
  - safety under loss, jitter, crashes, recoveries, partitions, and commands to
    arbitrary nodes (25 seeds).
- **Monitor** (`RaftValuesTest`): fabricated traces and final logs, each with one
  state-machine, apply-order, log-matching, majority-storage, or
  leader-completeness violation.
- **Scenarios** (`ReplicationScenarioTest`, `PartitionScenarioTest`): convergence,
  commits while a follower is down, and the EXP-0002 properties over 10 seeds per
  placement. `CommandLineTest` checks that every invalid command line is rejected
  before anything runs.

Lessons from [EXP-0009](../06-experiments/EXP-0009-raft-replication.md): see its
mutation table. Scripted peers make one-tick timing exact, so a test can assert
"commit index is still 0 at t=12" and catch commit-rule slips that cluster runs
would hide.

## PreVote checks (v1.1, implemented)

- **Scripted peers** (`RaftNodeTest`), one rule per test:
  - a pre-candidate keeps its term and vote, and only a majority of grants
    starts the real election;
  - granting changes nothing, including the voter's timer;
  - each of the voter's three conditions refused on its own, including the
    lease boundary (refused at 49 ticks, granted at 50);
  - proposals are not adopted, but higher-term refusals are;
  - stale, duplicate, and late grants;
  - return to follower on a same-term leader or a real vote;
  - a split election restarting with a pre-vote;
  - recovery forgetting leader contact;
  - a single-node cluster.
- **Monitor** (`RaftValuesTest`): a fabricated pre-candidate that changed its
  term is reported.
- **Cluster runs** (`RaftClusterTest`):
  - both safety sweeps run with and without PreVote;
  - the disruptive rejoin is gone in 10 of 10 seeds (with a control: present in
    all 10 without PreVote);
  - the minority-leader split with PreVote asserts safety in every seed and
    records the one leaderless seed exactly, instead of assuming liveness.
- **Surface:**
  - the `prevote=on|off` option and the optional lab header field;
  - the catalog's `-prevote` twins;
  - the pre-candidate color in the window;
  - a partition schedule that waits for a leader;
  - a golden master, `partition majority-leader prevote=on`, in `verify`.
- **Experiments:** EXP-0013 and EXP-0014 carry their own controls. The PreVote-off
  arm must equal the earlier dataset row for row.

## CheckQuorum checks (v1.2, implemented)

- **Scripted peers** (`RaftNodeTest`), one rule per test:
  - with no majority of replies in a window, the leader steps down in its term,
    keeping its vote. It refuses commands with no hint, stops heartbeats, and
    stands again when its election timer fires;
  - with a majority it stays, and each window starts empty;
  - refusals count, but earlier-term replies and repeats do not;
  - half of an even cluster is no quorum;
  - without CheckQuorum, no quorum timer ever starts;
  - a single node never steps down, and its checks come exactly every minimum
    timeout, even when timeouts are drawn from a range;
  - a new leadership starts with an empty set, and a higher term cancels the
    pending check;
  - with PreVote, the stepped-down leader becomes a pre-candidate in its term.
- **Monitor** (`RaftValuesTest`): leading a term again after its leadership
  ended is reported, also across a recovery. Leading the next term after an
  election is not reported.
- **Cluster runs** (`RaftClusterTest`):
  - both safety sweeps run in all four PreVote/CheckQuorum combinations;
  - a leader cut off alone steps down within 40 ticks, and every later command
    is refused;
  - with a majority kept, CheckQuorum changes no leader or term.
- **Surface:**
  - the `checkquorum=on|off` option and lab header field;
  - the catalog's four configurations;
  - the `stale-leader` scenario, including its wait for a leader;
  - wider charts beyond ten bars;
  - a golden master, `stale-leader prevote=on checkquorum=on`, in `verify`.
- **Experiments:** EXP-0015 and EXP-0016 carry controls (EXP-0002 and EXP-0014,
  row for row). They also compare each CheckQuorum run with its twin run
  without it, in every column but `events`.

## Time-series checks (v1.3, implemented)

- **Timeline** (`TimelineTest`): hand-built traces, one rule per test:
  - the state at the end of each tick;
  - crashes remove nodes, and a recovery resets the applied index;
  - a leader cut off from the majority is stale, and a heal restores the
    leader;
  - crashed nodes make no majority;
  - a higher term on the leader's side makes it unavailable;
  - the time metrics, and missing values when no leader is available;
  - inconsistent traces and two available leaders are rejected.
- **Golden run** (`StaleLeaderScenarioTest`): the timeline of the hand-checked
  `stale-leader` trace equals ADR-0014's prediction: 24 unavailable ticks, 31
  stale ticks, settled at t=104.
- **Runner and plan:**
  - `execute` runs each scenario once;
  - its run table equals `run`;
  - its timeline rows match each run measured alone;
  - its series samples are the group's runs at every tenth tick;
  - `series` lines parse, format, and reject unknown names and repeats.
- **Line chart** (`LineChartTest`): point scaling, distinct colors and dashes,
  pixels painted without a display, and validation (at most eight lines; x
  strictly increasing).
- **Report and command line:**
  - a plan with `series` writes the timeline and series tables and one chart
    per series and conditions;
  - a plan without `series` writes exactly what it wrote before;
  - more than eight scenarios with `series` fail before anything runs;
  - `timeline PLAN` is accepted and validated.
- **Fixture:** `timeline` on the smoke plan, in `verify`.
- **Experiments:**
  - EXP-0017's and EXP-0018's run tables equal EXP-0015's and EXP-0016's row
    for row;
  - EXP-0018 checks the timeline against EXP-0011's manual replays.

## Cluster checks (v1.4, implemented)

- **Shape** (`ClusterShapeTest`): at least one node and `RaftConfig`'s timing
  rule; `applyTo` keeps PreVote and CheckQuorum in all four combinations; an
  exact text round trip, the tag, the cells, and thirteen malformed lines.
- **Plan** (`ExperimentPlanTest`): `cluster` lines parse in any line order,
  format after the scenarios, reject repeats and malformed fields with a line
  number, and order runs scenario, cluster, conditions, seed.
- **Runner** (`ExperimentRunnerTest`):
  - the four cluster columns in the right place in all four tables;
  - each row equals its run measured alone on that cluster;
  - a cluster too small for a scenario fails before any run, and exactly the
    minimum is accepted;
  - the timeline summary groups like the run summary.
- **Demos on other sizes** (`RaftScenarioTest`, `ReplicationScenarioTest`,
  `PartitionScenarioTest`, `StaleLeaderScenarioTest`): on 3 and 7 nodes the
  demos keep their stories (re-election, catch-up, a two-node side that cannot
  commit, a leader cut off alone), with no violation; on the default size the
  trace equals the five-node run; below the minimum they fail with a message.
- **Catalog and report** (`ExperimentCommandsTest`):
  - each demo on a plan's cluster equals the demo run directly with that
    cluster's nodes and timing and its own options;
  - a script keeps its latency and options and takes the cluster's nodes and
    timing;
  - a plan naming the demos' own cluster gives the same rows as one naming
    none, plus the four columns (EXP-0019's control in miniature);
  - per-cluster bar and line charts, subtitles, and file names; the timeline
    summary file.
- **Fixture:** `experiment` on a cluster plan (`experiment-clusters.plan`, 24
  runs on two clusters), in `verify`.
- **Regeneration:** all eight earlier datasets and both timeline tables are
  unchanged; the new timeline summaries reproduce EXP-0017's and EXP-0018's
  recorded means.
- **Experiment:** EXP-0019's control cluster equals EXP-0016's and EXP-0018's
  rows.

## Client checks (v1.5, implemented)

- **Values** (`RaftValuesTest`): `RequestId`, the two messages, and the client
  notes validate their fields; entries and applied notes without a request
  print exactly as before, and with one they show it.
- **Monitor** (`RaftValuesTest`): hand-built traces for "executed twice in one
  incarnation", "ignored before executed", recovery resetting the record, and
  the state-machine check comparing requests.
- **Server rules** (`RaftNodeTest`, scripted peers and a scripted client):
  - a non-leader answers with its hint (or none) and appends nothing;
  - a member may not send a client request;
  - a leader appends requests with their IDs; the session executes request 1
    once and ignores its repeat, and a new number with the same command runs;
  - the leader that appended an entry answers every copy; a later leader that
    commits it, and every follower, stay silent;
  - after a recovery the sessions are rebuilt to the same decisions.
- **Client policy** (`RaftClientTest`, a real client and scripted servers):
  success from any server, refusals to the hint or the next server, timeouts
  to the next server with the same number, at-least-once's new numbers (any of
  which completes the command), at-most-once giving up, stale answers ignored,
  and its validation (including that it does not recover).
- **Clusters** (`RaftClusterTest`): clients are nodes but not members; a client
  with a one-tick timeout makes the leader append copies, which every server
  ignores while converging (in all four configurations); the same client in
  at-least-once mode runs the copies.
- **Demo** (`ClientScenarioTest`): the crash falls before the leader learns
  of the majority; each mode's outcome over seeds and configurations, and on 3
  and 7 nodes; the hand-checked client metrics of the default seed.
- **Experiments and command line:** `metrics clients` parses, formats, and
  guards client charts; the runner adds the five columns only then; `client
  MODE` is accepted and validated.
- **Fixtures:** the three `client` traces and a client plan, in `verify`.
- **Experiment:** EXP-0020.

## Latency checks (v1.6, implemented)

- **Shape** (`ClusterShapeTest`): an optional latency of at least 1 tick, a
  null one rejected naming the field; `latencyOr`, `columns`, `cells`, the
  `-lat` tag, and a text round trip; eight malformed latency fields.
- **Plan** (`ExperimentPlanTest`): latency lines parse and format, the
  all-or-none rule in both orders, and `clusterColumns()` with and without
  clusters and latencies.
- **Runner** (`ExperimentRunnerTest`): the `latency` column after `heartbeat` in
  all four tables and both summaries; each row is that run on that latency; a
  latency equal to the scenario's own changes no cell but adds the column.
- **Catalog and report** (`ExperimentCommandsTest`):
  - every one of the 32 demos builds its mesh with the cluster's latency, and
    on latency 2 equals its own run; the client's links too;
  - five demos on seven nodes with latency 3 equal the demo run directly;
  - a script takes the cluster's latency and keeps its options;
  - the smoke plan on the demos' shape with `latency=2` gives the same rows
    plus the column (EXP-0021's control in miniature);
  - chart file names (`-lat1`, `-lat4`), captions, and per-latency groups.
- **The client demo's limit** (`ClientScenarioTest`): with latency 1 the
  leader answers before it crashes and the third command runs once; with 2 and
  3 it runs twice in at-least-once mode.
- **Fixture:** `experiment` on a latency plan (`experiment-latency.plan`, 24
  runs on latencies 1 and 4), in `verify`.
- **Regeneration:** all earlier datasets unchanged.
- **Experiment:** EXP-0021's control cluster equals EXP-0019's rows.

## Read checks (v1.7, implemented)

- **Values** (`RaftValuesTest`): the read mode, query, reply, and observation
  validate their fields; `AppendEntries` and `AppendReply` print exactly as
  before with probe 0, and show a set probe.
- **The judge and the monitor** (`RaftValuesTest`): hand-built traces with a
  fresh read, a stale `LOCAL` read (measured, not a violation), a write
  acknowledged at the read's own first tick (not counted), an unset key, an
  ignored duplicate that sets nothing, a stale `READ_INDEX` read and a wrong
  value (each a violation), and acknowledgements out of index order.
- **Server rules** (`RaftNodeTest`, scripted peers and client): `LOCAL` answered
  at once only by a leader; a member may not query; `READ_INDEX` waits for a
  commit in the leader's term, starts a round sent to every peer at once, and
  is answered when a majority echoes it; old rounds, earlier terms, and probe 0
  confirm nothing, while a refusal echoing the round does; followers echo the
  probe when they accept the leader's term, refused entry included, and not
  when they refuse an earlier term (corrected in v1.14: rounds restart after
  a crash); a step-down refuses waiting reads.
- **Client policy** (`RaftClientTest`): reads as queries with their answer
  observed; reads retried in every mode with new numbers, keeping the first
  tick; inputs queued behind the current operation, also before the start
  tick; validation of keys and of which reply answers which operation.
- **Clusters** (`RaftClusterTest`): a writer and a reader in all four
  configurations under loss, every read judged; a single server confirming
  alone.
- **Demo** (`StaleReadScenarioTest`): the stale `LOCAL` read hand-checked and
  over 20 seeds; the `READ_INDEX` read waiting for the heal; no stale
  `READ_INDEX` read over seeds, losses, and configurations; the deadline path;
  3 and 7 nodes; the hand-checked read metrics.
- **Experiments and command line:** `metrics reads` parses, formats, and guards
  read charts; the runner adds the columns only then; `stale-read MODE`.
- **Fixtures:** both `stale-read` traces, hand-checked hop by hop, and a reads
  plan, in `verify`.
- **Experiment:** EXP-0022.

## Transfer checks (v1.8, implemented)

- **Values** (`RaftValuesTest`): `TimeoutNow`, the three observations, and the
  input validate their fields and print as expected.
- **The monitor** (`RaftValuesTest`): hand-built traces with an append during a
  transfer (a violation), appends after an abort or after leadership ended
  (fine), a same-term leader state that keeps the transfer going, and transfers
  started by a follower, by a leader of another term, and by a node never seen
  (each a violation).
- **The outcomes** (`RaftValuesTest`): `Transfers` decides completed, aborted,
  failed, and undecided transfers; keeps two at once in start order; matches an
  abort to its own term; and rejects an abort with no start.
- **Server rules** (`RaftNodeTest`, scripted peers and client): `TimeoutNow`
  at once to a caught-up target and only once; requests, queries, and commands
  refused with the target as hint; the abort after the minimum timeout and the
  return to accepting; a lagging target caught up first (an immediate
  `AppendEntries`, then `TimeoutNow` only when its reply shows the whole log);
  `TimeoutNow` starting a real election at once with and without PreVote, also
  from a pre-candidate; a stale one ignored; one at a leader or a candidate of
  its term failing; rejections for each reason; a step-down cancelling the
  timer; a recovery forgetting the transfer.
- **Demo** (`HandoverScenarioTest`): the three variants hand-checked; all three
  over seeds and configurations, with the abort bounding the wait; transfers
  under loss; 3 and 7 servers, a long timeout, and the minimum sizes; the
  summary line and the transfer metrics.
- **Experiments and command line:** `metrics transfers` parses, formats in
  group order, and guards charts; the runner adds the columns only then;
  `handover VARIANT`; the catalog's thirteen demos per configuration.
- **Laboratory:** the script line round-trips and is validated; a recorded
  transfer replays to the same trace; the controller and the button; the window
  under Xvfb (`tools/LabWalkthrough.java`).
- **Fixtures:** the `transfer` and `lost-target` traces, hand-checked hop by hop,
  and a transfers plan, in `verify`.
- **Experiment:** EXP-0023.

## Snapshot checks (v1.9, implemented)

- **Values** (`RaftValuesTest`): `Snapshot` validates its index, term, and
  executed count, copies and freezes its maps, and prints sessions as ranges;
  `InstallSnapshot` refuses a snapshot of a later term; the three observations
  validate; the options keep the threshold.
- **The monitor** (`RaftValuesTest`): hand-built traces for a snapshot taken
  below the applied index, with the wrong term, or over an index nobody
  applied; apply order after an install (`k + 1`, not 1); exactly-once from an
  installed snapshot (the requests it covers count as executed, and only
  those); final logs with offsets (matching only where both keep entries, a
  covered index counted as held, every log needing an offset).
- **Server rules** (`RaftNodeTest`, scripted peers): compaction at the
  threshold and only of applied entries; the consistency check at, below, and
  against the snapshot; `InstallSnapshot` only to a peer that needs compacted
  entries, then `AppendEntries` again; a matching suffix kept, a conflicting
  or short log discarded; a covered or stale snapshot changing nothing;
  recovery from the snapshot with its sessions (a retried request stays a
  duplicate); a read answered from the snapshot's state.
- **Cluster** (`RaftClusterTest`): `converged()` false for an impossible start
  whose logs differ below their common last entry; true for fully compacted
  logs.
- **Demo** (`CatchUpScenarioTest`): both golden runs hand-checked (installs,
  applied indexes, metrics); thresholds 0, 1, and 8 over seeds and
  configurations; 3 and 7 servers; the summary and node lines. The `client`
  demo's crash rule counts snapshot coverage (`ClientScenarioTest`).
- **Experiments, command line, laboratory:** `snapshot=N` in cluster lines
  (all or none, columns, tag, round trip) and `metrics snapshots`; the
  timeline's applied index after an install or restore; `snapshot=N` on the
  command line and in the lab header; the read model's absolute indexes and
  the inspector's snapshot row.
- **Fixtures:** the `catch-up` traces with and without snapshots, hand-checked,
  and a snapshots plan, in `verify`.
- **Experiment:** EXP-0024.

## Membership checks (v1.10, implemented)

- **Values** (`RaftValuesTest`): `Membership` counts members only (a tie is no
  majority), adds and removes one server, refuses a member twice or a
  non-member, says when two memberships are one server apart, and copies its
  set; `AddServer` and `RemoveServer` know what they change; configuration
  entries, observations, `RequestVote`'s transfer flag, and a snapshot's
  membership print only when set; the options keep the vote lease.
- **The monitor** (`RaftValuesTest`): legitimacy over the leader's own
  membership (a spare's vote does not count, nor an outsider's own); a
  configuration entry two servers apart, before an entry of the term was
  applied, or before the previous configuration entry was applied; memberships
  durable across a crash; final logs over the latest committed membership.
- **Server rules** (`MembershipTest`, scripted peers):
  - a spare stands only once a configuration includes it, and ignores
    `TimeoutNow` until then;
  - an outsider stands without counting its own vote, and stops once it knows
    its removal committed (until a recovery forgets the commit);
  - votes, commits, and acknowledgements count members only;
  - catch-up: one fast round, a round of exactly the minimum timeout, ten slow
    rounds, no progress, and progress restarting the timer;
  - the wait for a commit in the term, a removal at once, and a leader
    removing itself and stepping down at the commit;
  - every refusal, the abort on lost leadership, fallback on truncation, the
    vote lease and its expiry, the transfer flag, and snapshots that keep a
    compacted membership.
- **Cluster** (`RaftClusterTest`): spares joining and a leader leaving through
  the log; spare validation; a property test with two additions and two
  removals under loss, jitter, and a crash in all eight configurations (all
  128 changes commit, no violation).
- **Demo** (`MembershipScenarioTest`): the three variants with metrics, the
  removed server's disruption and what the lease and PreVote change, every
  configuration with and without snapshots over seeds, other sizes, and how
  changes are listed.
- **Experiments, command line, laboratory:** the timeline's availability over
  the leader's own membership; `metrics membership`; eight configurations in
  the catalog; `leasevote=on` on the command line and in the lab header.
- **Fixtures:** the `membership` traces (add, remove, remove-leader, and
  remove with the lease), hand-checked, and a membership plan, in `verify`.
- **Experiment:** EXP-0025.

## Client feature checks (v1.11, implemented)

- **Values** (`RaftValuesTest`, `RaftClientTest`): `ClientPolicy` requires a
  home exactly for follower reads, a window of at least 1, and a start and a
  timeout of at least one tick; a floor lies between 1 and its sequence number
  and prints only when set; `Sessions` counts a number below the floor as
  executed and forgets it; a snapshot keeps floors, refuses a kept number
  below one, and prints the floor first; an answered `QueryReply` may carry no
  leader.
- **The client** (`RaftClientTest`): a window keeps several operations
  outstanding, each retried on its own timer (`request-1`, `request-2`, …),
  while a window of 1 keeps the one `request` timer; the floor is the lowest
  write without a success, sent only by a client with a window, and a reader
  with a window sends none (the crash fixed during the work); follower reads
  start at home and retry at the hint or the next server.
- **Server rules** (`ClientFeaturesTest`, scripted peers): a follower asks its
  leader for a read index, batches the queries that arrive meanwhile, and
  answers once it has applied the index; it refuses without a leader, on a
  refusal, and when the `readindex` timer gives a request up; a leader holds a
  request like its own query (a commit in the term, then a probe round) and
  refuses one from an earlier term, while transferring, or once it steps down.
- **Cluster** (`RaftClusterTest`): property tests for pipelined clients
  (sessions forget below their floors, no duplicate, no violation) and for
  follower reads under loss, jitter, and crashes (never stale).
- **Demos** (`PipelineScenarioTest`, `ReadersScenarioTest`): finish times of
  40 + 128/`W` without faults, reordering under jitter only with a window above
  1, both readers' golden runs derived tick by tick (288 and 600 read ticks,
  18 read-index requests), stale reads over seeds and configurations, other
  sizes, and the summaries.
- **Laboratory** (`LabClientsTest`, `LabControllerTest`, `LabPanelTest`):
  clients numbered after the servers, with their policies; the header's
  `clients`, `reads`, and `window`, printed only when set; operations handed
  through the command action and what is refused (a read to a server, a
  duplicate write, a crash or a transfer involving a client); the view of
  each operation; the controller's enabled actions; clients drawn as squares
  and listed in the inspector; a script with clients replayed to the same
  trace.
- **Fixtures:** the `pipeline 1` and `pipeline 4` traces, both `readers`
  traces, a lab script with clients, and a clients plan, in `verify`.
- **Added from the mutation probe** (every one checked against its mutant):
  - the client: an abandoned write's outcome, `outcome` past the last
    operation, a window-1 client's timer name, and a follower reader's guess
    after a refusal with and without a hint;
  - values: a request's order including its floor, a read-index message
    without its read, and the largest session over two clients;
  - follower reads: across a crash, a new leader's term, an election won with
    reads queued, a snapshot that reaches the read index, and a higher term
    that leaves the follower without a leader;
  - the leader: a request from an earlier term, and the read index saved when
    the probe round started;
  - metrics and demos: the readers' finish ticks, reordering against an
    independent count of first executions under at-least-once retries, the
    busiest server on a tie, and the pipeline's policy and its summary when n1
    does not lead;
  - the laboratory: setup changes that keep clients, a read's answer text, the
    size rule for a script with clients, cutting every server off from the
    clients, the inspector's client fields, and the clients' band.
- **Experiment:** EXP-0026.

## Session expiry checks (v1.12, implemented)

- **Values** (`SessionExpiryTest`): a request's session prints only when set
  and orders requests; a keep-alive needs a session, and no client sends a
  server's command; an answer is not applied and expired at once; a
  registration entry carries a request in no session, a keep-alive one in a
  session; an entry's time is never negative and prints only when set; a
  registered session keeps nothing below its floor; a snapshot keeps only
  sessions it covers; the timeout survives every other configuration change.
- **Sessions** (`SessionExpiryTest`): implicit and registered sessions side by
  side; a duplicate counts as activity; a timeout of 0 never expires; a session
  expires only when idle for more than the timeout (the bound itself does not);
  a session is open only for its own client; a snapshot keeps and restores
  registered sessions with their activity.
- **Server rules** (`SessionExpiryTest`, one real server alone or with
  scripted peers): registration and its reply; requests in a live, a borrowed,
  and an unknown session; expiry at the exact entry, by the entries' times and
  not the follower's clock; refusals with the hint, and a transferring leader's;
  recovery from a snapshot with registered sessions.
- **The client** (`SessionClientTest`, scripted servers): registration before
  any operation, retried with a new number to the hint, the next server, or
  after a timeout, ignoring stale refusals and late successes; keep-alives
  only when idle, and the guess moved by an unanswered or refused one; a
  stopping client abandons everything, later inputs included; a re-registering
  one resends with new numbers, ignores refusals meanwhile and expiry answers
  about its old session; reserved commands refused.
- **The floor and keep-alives** (corrected before v1.19): `SessionClientTest`
  checks that a write sent while a keep-alive is unanswered carries the
  keep-alive's number as its floor, and the next number once it is answered or
  refused where it went; `RaftClusterTest` runs the schedule that broke the
  monitor before the correction (seed 42, jitter 4: a write overtook a
  keep-alive) and asserts the floor, the applied entries, and no violation.
- **The monitor** (`SessionExpiryTest`, hand-built traces): a request run in a
  session never opened, expired, or another client's; an expired answer in an
  open or an implicit session; two servers expiring different sessions at one
  index; an expiry of a session not open or before another index; recovery and
  restored snapshots.
- **Demo** (`SessionsScenarioTest`): the expiries at jitter 0 by tick and index
  for both policies, timeouts 0 and 150, faults and inputs at their ticks over
  development seeds in four configurations, other sizes, and the summaries.
- **Experiments and the command line** (`ClusterShapeTest`,
  `ExperimentPlanTest`, `ExperimentRunnerTest`, `ExperimentCommandsTest`,
  `CommandLineTest`): `expiry=T` in cluster lines, all or none; `metrics expiry`;
  the catalog's sessions demos with their default timeout; `sessions` and
  `expiry=` on the command line.
- **Laboratory** (`LabClientsTest`, `LabPanelTest`): clients that register
  with a timeout; the header's `expiry`; a client cut off until its session
  expires; the inspector's session row and the line under a stopped client.
- **Fixtures:** both `sessions` traces and an expiry plan, in `verify`.
- **Experiment:** EXP-0027.

## Lease and clock checks (v1.13, implemented)

- **Clocks** (`ClockTest`, scripted behaviors on a real network, and
  `NodeClock` directly): exact clocks read true time; a slow clock reads less
  and its timers fire later; a fast clock fires at the first tick its reading
  is due, and a reading already reached is due now; a pending timer keeps its
  due reading across changes of rate; a clock fault is traced, validated (1 to
  4000, known nodes only), refused from inside a node's callback, ignored when
  the rate does not change, and outlives a crash and a recovery.
- **Server rules** (`LeaseReadTest`, one real server with scripted peers): a
  majority's echo starts a lease that answers at once until it ends, then
  falls back to ReadIndex; the lease is in the leader's own ticks, so a slow
  clock stretches it in true time; a transfer gives the lease up for the rest
  of the term, and a leader elected again leases again; a recovered leader,
  whose rounds count from 1 again, counts no echo from before its crash; a
  lease read waits for
  the first commit of the term even under a lease; a late echo of an earlier
  round does not shorten the lease; a single server leases from its own
  rounds; the log's time
  never runs backwards across a leader change and a snapshot; the
  configuration's rules; and what each value prints.
- **The monitor** (`RaftValuesTest`): a hand-built trace of a stale lease read
  is a violation; `RaftClusterTest` runs lease reads with exact clocks over
  seeds and finds none stale.
- **The voters' rules** (`RaftClusterTest`, corrected in v1.18): two scripted
  schedules with exact clocks, each of which gave a stale lease read before
  the correction. Under PreVote alone, a follower that granted a pre-vote and
  then echoed the leader's round refuses the vote; under the vote lease, a
  follower that echoed, crashed, and recovered while the lease held refuses
  it. Each asserts the replies at their ticks, the leaders, and no violation.
- **Demo** (`DriftScenarioTest`): the reads' answers at jitter 0 for an exact
  and a slow clock, the rates at which the lease outlives the cut, faults and
  inputs at their ticks over development seeds in three configurations, the
  cut taking the server that led at t=79 (not always n1), a former leader
  showing no lease, other sizes, the modes it accepts, and the summaries.
- **Experiments and the command line** (`ExperimentRunnerTest`,
  `ExperimentCommandsTest`, `CommandLineTest`): `metrics lease`; the catalog's
  drift demos in the six configurations with a vote rule; `drift` and `lease=`
  on the command line.
- **Laboratory** (`LabSessionTest`, `LabScriptTest`, `LabPanelTest`,
  `ClusterViewTest`): a clock change recorded, replayed, and shown with the
  lease; no lease shown for a crashed leader; the `clock` line and the
  header's `lease`; the inspector's clock and lease rows; the Set clock
  control, for servers only; the view's checks on clocks and leases.
- **Unchanged:** every earlier fixture and committed dataset; `SessionExpiryTest`
  pins a snapshot's time (`time=10`).
- **Fixtures:** the `drift` traces at rates 1000 and 100 and a lease plan, in
  `verify`.
- **Experiment:** EXP-0028.

## Confirmed-leader checks (v1.14, implemented)

- **Timeline** (`TimelineTest`, hand-built traces with deliveries): a vote and
  a refusal confirm, each for exactly the window; a one-tick window; a window
  below one is refused; the metric is missing when nothing was confirmed; a
  refused vote, a reply of an earlier or a later term, a request, and a reply
  from a server outside the membership confirm nothing; what a leader heard
  in an earlier term or before a crash is forgotten; a leader cut off on the
  small side is neither available nor confirmed; two of five is not a
  majority.
- **Runner** (`ExperimentRunnerTest`): `unconfirmed_ticks` in the timeline
  table and its summary only with `series confirmed`; the three earlier
  metrics otherwise.
- **Cluster** (`RaftClusterTest`): `config()` returns the configuration the
  servers were built with.
- **Fixture:** the timeline table of the stale-leader demo, with and without
  PreVote, at 0 and 300‰, in `verify`; an independent recomputation from the
  printed traces gave the same values.
- **Experiment:** EXP-0029.

## Laboratory membership checks (v1.15, implemented)

- **Setup** (`LabMembershipTest`): spares numbered after the members and
  before the clients; every copy of a setup keeps them; none by default; a
  negative count refused.
- **Script:** a header with `spares=1` and both lines round-trip exactly; a
  spare is an unknown node without `spares=`; malformed lines are refused.
- **Session:** n1 adds n6 (committed at t=48) and removes n2 (at t=124); n3,
  not leading, refuses a change visibly; the recorded script replays to the
  same trace; a client either way and an unknown server are refused before
  anything is recorded.
- **View:** before any leader the committed membership counts and the spare
  is outside; a client is never outside; a view without a membership has
  every server inside; the leader's own membership counts an added server
  before its change commits.
- **Panel** (`LabPanelTest`): Add to cluster disabled with no leader, enabled
  for the spare, then Remove from cluster for a member; the members row; the
  dashed ring around a removed server and not around a member; neither
  control for a client.
- **Commands and catalog** (`CommandLineTest`): `lab spares=N` with and
  without clients, a negative count refused; a script with spares runs on its
  own five members and is refused on seven.
- **Fixture:** `lab-membership.script` replayed in `verify`.
- **Experiment:** EXP-0030.

## Read batching checks (v1.16, implemented)

- **Server** (`ReadBatchTest`, one real `RaftNode` with scripted peers and a
  scripted client, every tick derived by hand first):
  - reads that arrive while a round is outstanding wait and share the next
    round; a late echo of the outstanding round answers none of them; without
    batching each read has its own round (T1). A leader that gave a waiting
    read the outstanding round's number would answer all three at t=14;
  - a waiting follower request keeps the index it was served with, 1, not the
    2 committed before its round started (T2);
  - a step-down refuses the reads waiting for a round after those waiting for
    echoes (T3); a crash loses them, and the next leadership counts rounds
    from 1 again (T4); a transferring leader refuses new reads and still
    starts the round its waiting reads need (T5);
  - a lease read is answered at once during a round; a fallback waits and
    stays a ReadIndex read although a lease began meanwhile (T6);
  - two followers' requests and a query share one round (T7); a single
    server never waits (T8);
  - batching off is the configuration without the flag, and its replies come
    at the ticks `RaftNodeTest` expects without it (T9); that off changes no
    earlier behavior is shown by every fixture and committed dataset;
  - a membership that shrinks to the leader while a read waits: the next read
    answers it, through the re-check with batching and through its own round
    without, at the same ticks (T10);
  - every change of the configuration keeps the flag, and every older
    constructor leaves it off (T11);
  - five servers, a writer and three readers with four reads in flight, at
    followers or at the leader, jitter 2 and 50‰, the crash of n3 or a
    partition of n1 and n2, four configurations, seeds 1–4: no violation, and
    with the crash every one of the 36 reads answered (T12);
  - from the probe: a read queued for the next round before the membership
    shrank to the leader is answered once (T13); a leader elected again
    without a crash starts no round for a read it refused when it stepped
    down (T14);
  - from the build audit: a read that arrives in the tick its round went out
    waits for the next round; the order of events decides, not the tick
    (T15).
- **Metric** (`RunMetricsTest`): `probe_rounds` equals an independent count of
  distinct (leader, term, round); a leader that leads twice, its rounds
  restarting at 1 after a crash, counts both terms; probe 0 and repeated
  rounds do not count; with a lease bound the count is the leader's
  broadcasts, one plus its heartbeats. `ExperimentPlanTest`: `metrics rounds`,
  and `chart probe_rounds` only with it. `ExperimentRunnerTest`: the set of
  every group.
- **Demo** (`ReadersScenarioTest`): the golden masters' numbers in code (6
  and 12 rounds and the ticks they start at, 332 and 632 read ticks, 192 and
  216 `AppendEntries` from n1 against 444 and 264, 472 and 484 messages at the
  busiest server, last answers at t=73 and t=101); the mechanism at jitter 0
  on seeds 1–5 (36 rounds become 6, read ticks grow by 44, the busiest server
  handles 504 fewer messages; 12 rounds in follower mode); no stale read with
  batching in the stale-read demo, in the drift demo at rates 1000 and 950,
  and in every batching readers demo of the catalog; two catalog names run
  the demo with batching and the configuration their other suffixes name.
- **Commands, catalog, and laboratory** (`CommandLineTest`,
  `ExperimentCommandsTest`, `LabScriptTest`, `ClusterShapeTest`):
  `batchreads=on|off` for the Raft demos and `lab`, `batchreads=maybe` refused;
  the 16 catalog names with `-batchreads` last; the header round trip, a
  header without the field read as off and written back unchanged; a plan's
  cluster keeps the flag.
- **Unchanged:** every earlier fixture and committed dataset; off, the code
  runs the same operations in the same order.
- **Fixtures:** `readers-read-index-batchreads.trace`,
  `readers-follower-batchreads.trace`, and a rounds plan's run table, in
  `verify`.
- **Mutation probe:** 39 single-edit mutants and a control on a snapshot of
  `20a0119`. 35 were killed by `test` and one by `verify` only (a catalog
  name run without batching changed the rounds plan's fixture; a test now
  kills it). Two survived both and now fail T13 and T14: the drain clearing
  its queue only after starting the round, and a step-down that refused the
  reads waiting for a round but kept them. One was equivalent: the re-check
  run without batching too; the build audit's simpler form of the re-check
  removed it. The probe of the integrated code and the regression are in
  [verification](../01-project/verification.md).
- **Experiment:** EXP-0031, all nine hypotheses supported on seeds 101–200.

## FIFO order checks (v1.17, implemented)

- **Values** (`FifoOrderTest`): `after=` prints last and only when set; a
  request names only a lower number, under a floor from 1 to that number, and
  a keep-alive names none; `identity()` drops the floor and the predecessor;
  `predecessor()` is an identity in the same session; `RequestHeld` needs a
  predecessor; every `ClientPolicy.with...` keeps `fifo`, which only an
  exactly-once policy may have.
- **Client** (`RaftClientTest`, `SessionClientTest`, scripted servers): a
  write names its outstanding previous write, skips reads, and names none once
  that one succeeded; a window of 1 sends exactly what a plain client sends;
  registering again resends in issue order with new numbers; a success for a
  number from the old session completes nothing (and, without FIFO order,
  still completes the write, as before).
- **Leader** (`FifoOrderTest`, scripted peers): a write that arrives before
  its predecessor is held and follows it into the log with one broadcast; a
  chain arriving backwards; a predecessor in the log, compacted, or below the
  floor releases at once; a newer copy replaces a held one; a step-down
  refuses with no hint, a transfer with the target; a crash loses the held
  writes, also when the server leads again; a follower refuses; two clients'
  chains are independent.
- **Monitor** (`FifoOrderTest`, hand-built traces): a write run before its
  predecessor is caught, per incarnation; after it, or after a snapshot that
  covers it, nothing; duplicates and expired copies are not checked; copies
  that differ only in what they name are one request.
- **Cluster** (`RaftClusterTest`): FIFO clients with four or eight writes in
  flight, under jitter, loss, a leader crash, and a partition, seeds 1–20,
  never reorder, never run a write twice, pass every monitor, and finish all
  16 writes by t=1000; the same runs without FIFO order reorder (in at least
  one run per window, as the test asserts; in 60 of 60 when last measured).
  A leader elected again after a step-down releases no write it refused
  (S4b). FIFO order and read batching survive each other's copies of a lab
  setup. A registered FIFO client cut
  off past its session timeout keeps its order across the expiry.
- **Demo** (`PipelineScenarioTest`): without jitter a FIFO run is the plain
  run but for `after=`, its name, and two summary fields; at seed 1 with
  jitter 2 the plain run reorders and the FIFO run holds and does not; a FIFO
  window of 1 equals a plain one, event for event and in every metric; no
  FIFO window reorders at jitter 2 with 100‰; the summary's `held=` equals
  `held_writes`.
- **Commands, catalog, laboratory:** `pipeline 4 fifo=on`, `fifo=maybe`
  refused, `raft fifo=on` an unknown option, `lab ... fifo=on` and its need
  for clients (`CommandLineTest`); the four `pipeline-W-fifo` names in each
  configuration (`ExperimentCommandsTest`); `metrics fifo` and its chart guard
  (`ExperimentPlanTest`); `held_writes` counts the holds (`RunMetricsTest`);
  the header's `fifo=on` (`LabScriptTest`); a lab script whose FIFO client's
  second write is held (`LabClientsTest`).
- **Fixtures:** `pipeline 4 fifo=on` at seed 0, and at seed 1 with jitter 2
  (five holds, checked by hand), and the `experiment-fifo.plan` table, in
  `verify`. Every earlier fixture is unchanged.
- **Experiment:** EXP-0032 (2400 runs, H0–H6 supported): no FIFO run
  reordered, and in every loss-free pair a FIFO run held a write exactly where
  its twin reordered.

## Clock drift checks (v1.18, implemented)

- **Network** (`ClockTest`): at seed 0 and drift 300 each named clock draws
  once from its own stream (n1 758, n2 713), traced at t=0 in ascending
  order whatever order the nodes are named in, its timers in its own ticks
  (n1's timer of 20 fires at t=27, then t=53); one draw per clock in
  `draws()`; the header's `drift=300`. Without drift nothing is drawn or
  traced and the header is as before; only named clocks drift; a rate drawn
  at exactly 1000 is not traced but its draw counts; the drift is validated
  (0 to 999); rates are drawn once and before the start; a call refused for
  an unknown node draws nothing and leaves the one call allowed.
- **Cluster** (`ClockDriftTest`): every server's clock drifts and no
  client's (seed 0: 758, 713, 922, 1194, 1120; n4 leads at t=25). A
  follower whose clock runs at 4000 deposes the leader under the vote lease
  alone (n1 steps down at t=71; n2 leads term 5 at t=95) and not under
  PreVote (n2 stays a pre-candidate in term 1).
- **Where a lease starts** (`LeaseReadTest`): a slow echo starts no later
  lease (to 20 from the round's start, not to 27 from the echo); one echo
  of five starts none.
- **Metrics** (`RunMetricsTest`, `ExperimentRunnerTest`): only the rates in
  force at the end of a tick enter the spread (3000, never 6000); the spread
  is rounded up (1436 at seed 1); the first leader's rank counts servers only
  (3, not 5 with the clients); no rank before a leader; the all-groups list
  ends with `CLOCKS`.
- **Demo** (`DriftScenarioTest`): the followers at 4000 at seed 0 (n5 leads
  term 3 at t=96, after n1's lease ended at t=93: 2 reads under the lease, 11
  fallbacks, no stale read, no overlap); the fault scaling drawn rates under
  drift 300 (n4 at 250 runs at 298; no change at 1000; the followers at
  2000; the floor of 1); the rates refused under drift 47; overlaps of 10,
  3, 0, 0 at rates 100, 250, 500, 1000 and none for ReadIndex; the followers'
  faults at their ticks over development seeds, with no stale read at any of
  their rates; seeds 1–5 at drift 47 with both vote rules, with and without
  loss: spread at most 1100, no overlap, no violation.
- **Plans and commands** (`ExperimentPlanTest`, `ExperimentRunnerTest`,
  `ExperimentCommandsTest`, `CommandLineTest`): `drift=D` in every
  conditions line or none, its format and errors; the `drift` column after
  `loss` in every table, a drift of 0 equal to none, a drift-300 run equal to
  the run measured directly; bar labels, `-dD` line charts, and a line
  through its own drift's samples only; the catalog's six followers demos in
  each configuration with a vote rule, each the demo's own run; a plan that
  pairs a refused rate with a drift fails before any output; `drift=D`,
  `clock=`, flood's refusal, and the refused rates on the command line,
  before anything runs.
- **Laboratory** (`LabScriptTest`, `LabSessionTest`): the header's
  `drift=300` after `loss=`; a session's servers at their drawn rates, its
  client exact, and the script's replay giving the same trace. An Xvfb
  walkthrough with `drift=300` showed each server's drawn rate.
- **Fixtures:** `drift lease 4000 clock=followers` and `drift lease 1000
  drift=300` at seed 0 (checked by hand), and the `experiment-clocks.plan`
  table, in `verify`. Every earlier fixture is unchanged.
- **Experiment:** EXP-0033, drafted (not run).

## Session retention checks (v1.19, implemented)

- **Server** (`SessionRetentionTest`, one real leader with scripted clients,
  latency 1): a copy of a registration (same client and number) opens nothing
  while its session is open and is answered with it (index 3, session 2), a
  new number or another client's number 1 opens a session; a copy after its
  session expired opens another (session 3 at t=41); the bound of 2 evicts the
  least recently used, a write and a copy counting as use (n3's session 3 at
  index 5, then n4's session 5 at index 8, not n2's); a snapshot at index 4
  prints `registered={2=n2#1:2 last=4, 3=n3#1: last=3}`, and after a crash
  and a restore n4's registration evicts n3's session as before; an
  installed snapshot counts toward the peak; value printing and the
  snapshot's bounds on a session's latest index.
- **Monitor** (`SessionRetentionTest`, hand-built traces): a second session
  for an open registration; a copy with none open; an eviction of a session
  that was not the least recently used; an eviction before an entry that
  opens nothing; a server restored past a copy, whose index names no
  session; two servers deciding differently on one registration; two servers
  removing one session in different ways (`[3 (evicted)]`).
- **Client** (`SessionClientTest`): with `retried`, the same number on every
  registration attempt and a new number after an expiry; a keep-alive retried
  to the next server and to the hint, none for a stale refusal, none while
  one is outstanding, none after an expired answer; a late success that makes
  its leader the guess; the floor held by an unanswered retried keep-alive,
  and through a refusal (floor 2 where a client without retries sends 3).
- **Demo and metrics** (`SessionsScenarioTest`, `RunMetricsTest`,
  `ExperimentRunnerTest`): seed 9's copy (7, 0, 7 registrations, copies, and
  open sessions without retries; 6, 1, 6 with them); the bound of four at
  seed 0 with its three evictions (indexes 16, 22, 27) and its summary line;
  bound 3 under loss in four configurations with no violation and a peak of
  3; seed 27's retention values with and without retries; the counting rules
  on an in-test cluster under a bound of one; the retention columns last,
  and only with `metrics retention`.
- **Property** (`RaftClusterTest`): six registered clients (retried or not,
  FIFO or not, stopping or registering again) under a leader crash, a
  partition, snapshots, a bound of 3, a timeout of 40, and loss, over the
  four base configurations: 256 runs, no violation, never more open sessions
  than the bound; copies, evictions, retried keep-alives, and installed
  snapshots all occur.
- **Plans and commands** (`ExperimentPlanTest`, `ExperimentCommandsTest`,
  `CommandLineTest`): `maxsessions=N` in cluster lines, its format, column,
  tag, and errors, all lines or none; the catalog's 31 demos per
  configuration, the `-retried` entries running exactly what the command
  line runs (drift included); a bounded plan without registering clients, or
  with a script without them, refused with its message; `retried=on|off`;
  `maxsessions=N` refused on every other demo, taken by `sessions` with or
  without a timeout and by `lab` with clients and `expiry=T`.
- **Laboratory** (`LabClientsTest`): the header's `maxsessions=N` after
  `expiry=T`, refused without clients or a timeout; a bounded session with
  two clients replays to the same view and trace. An Xvfb walkthrough with
  `expiry=40 maxsessions=1 clients=2` ended with parity true and both clients
  expired; without `expiry=` it printed its usage and exited 2.
- **Fixtures:** `sessions reregister retried=on maxsessions=4 expiry=0` at
  seed 0 (checked by hand), and the `experiment-retention.plan` table, in
  `verify`. Every earlier fixture is unchanged.
- **Experiment:** EXP-0034, drafted (not run).

## Commands that commit (v1.20, implemented)

- **Timeline** (`TimelineTest`, hand-built traces, every value derived by
  hand): a leader's client command commits for exactly the window (window 5:
  committing at t=3 to 7 and 10 to 14; window 1: only t=3), while its no-op
  and a follower's apply count for nothing and nothing confirms it; a
  configuration entry, a registration, a keep-alive, and an earlier-term
  entry do not count, and both stall metrics are then missing; a new term, a
  crash, and a partition end the series; stalls count from the first
  committing tick (5 ticks, the longest 3; none when committing to the end);
  a commit outlasts its replies (five servers, window 10: committing at
  t=18–27, confirmed only at 18–19, 1 stalled and 9 unconfirmed ticks); and
  writer runs on seeds 1–3 at 0 and 300‰ are never committing or confirmed
  above `available`, with no stall without loss.
- **Runner and plan** (`ExperimentRunnerTest`, `ExperimentPlanTest`):
  `TimeMetric.reported` gives the two stall metrics only with
  `committing`, after `unconfirmed_ticks`; the `command` run commits at t=54
  and stalls 27 ticks in one stretch, the quiet run has two empty cells; the
  summary ends with `longest_stall_max`; the series table samples 1.00 at
  t=60 and 70; `series committing` parses and formats back.
- **Writers** (`ExperimentCommandsTest`): both writer scripts at their own
  seed 0 are committing from their first client commit (t=36 every 10 ticks,
  t=31 every 5) to t=400, with n1 confirmed by its votes at t=27; at seed 45
  and 300‰, committing 1, 1, 1 and confirmed 1, 0, 1 at t=108–110 (the
  exception on a real run, which also depends on the laboratory's same-tick
  order and the client's retry rule). The two EXP-0035 plans load with the
  other committed plans.
- **Coupling** (`RaftClusterTest`): with the writer at 300‰, seeds 1–3, in
  the four base configurations, and with snapshots and a leader crashed at
  t=150 and recovered at t=200, every up server has applied exactly its
  commit index at the end of every tick: the series reads commits from
  applies, and a change that defers applying fails here first.
- **Fixture:** the timeline table of the replicate and pipeline-4 demos on
  seeds 1–3 at 0 and 300‰ with `series committing`, checked by hand
  (replicate: 87 stalled ticks after its last command; pipeline-4: 307 or
  311), in `verify`. Every earlier fixture is unchanged.
- **Experiment:** EXP-0035, run on the held-out seeds (H0–H7 supported).

## Joint consensus and catching up ahead (v1.21, implemented)

- **Values** (`JointConsensusTest` J0): `n1,n2,n3->n1,n4,n5` prints with the
  outgoing half first; its members are both halves; `{n1,n2,n3}` and
  `{n1,n4,n5}` are not majorities, `{n2,n3,n4,n5}` and `{n1,n2,n4}` are;
  `leaving()`; the allowed transitions (into a joint membership that leaves
  the simple one, out of it to its incoming half, never straight from C_old
  to C_new); a joint membership refuses `with` and a simple one `leaving`;
  invalid joint memberships and joint or empty targets are refused.
- **The monitor** (`RaftValuesTest` M1, hand-built traces): entering and
  leaving a joint membership is allowed; going back to C_old, going on to
  C_new before C_old,new was applied, and going from C_old to C_new straight
  are violations; a leader elected with C_old's majority only ("not a majority
  of both halves of ..."); final logs whose applied entries lack a majority of
  one half.
- **Server rules** (`JointConsensusTest`, scripted peers, every tick derived
  by hand):
  - J1: a joint change catches both new servers up, appends C_old,new at
    t=13, commits nothing with C_new's majority alone (t=15), commits it with
    both (t=16), appends C_new at once to the new members only, and ends at
    t=18; J1b: the slowest learner sets the timer (abort at t=16); J1c: a
    target with no new server is ready at once;
  - J2 and J2b: a candidate in C_old,new asks all four others and needs both
    majorities, and loses with C_new's alone; J2's heir of a later term
    refuses a removal and a transfer for the joint configuration alone
    (t=12), then appends C_new for a change it did not start;
  - J3: a leader outside C_new stops counting itself and steps down when C_new
    commits; J4: everything else is refused while joint, for a starter and for
    an heir; J4b: an heir refuses a change and a transfer until its own C_new
    commits (t=15), then starts them (t=17); J10: an inherited uncommitted
    entry of an earlier term still makes a change wait;
  - J5: a server only in C_old still stands; J6: snapshots, recoveries,
    truncations, and an installed snapshot keep and restore joint
    configurations, and a kept C_new above the snapshot stays;
  - J7, J8, J9: a server caught up ahead gets its first entries on the
    input's tick, makes an addition ready at once, has no deadline, survives
    an aborted addition, and is forgotten on a step-down and on a recovery;
    once added it is no longer caught up ahead.
- **Each call site of `Membership.isMajority` has its own test.** "One method
  carries the joint rule" holds only while every decision calls it, so a test
  fails when any one of the five call sites counts C_new alone: commitment
  (J1), votes and pre-votes (J2b), and CheckQuorum, the lease, and ReadIndex
  confirmations (J11). J11 (`decisionsNeedBothHalvesAcrossACut`) cuts a
  `RaftCluster` so the leader's side holds all of C_new but no majority of C_old, in three
  configurations: it answers 2 lease reads (under the lease it held before the
  cut) and no ReadIndex read, and steps down under CheckQuorum at t=95.
- **Property test** (P1): 1056 joint changes to four targets (the leader
  staying, the leader replaced, no server in common, all six), under six
  faults (none, the leader crashed or cut off, a new server crashed, another
  member crashed, the leader and a new server cut off), in 22 configurations
  (PreVote, CheckQuorum, the vote lease, snapshots, a lease bound with read
  batching), seeds 1–2: no violation by either monitor, and every target
  committed.
- **Demo** (`MembershipScenarioTest` S1, S2): the ahead addition commits 2L
  after its request; four steps take 12L and one joint change 6L; removed
  servers are stopped the tick after their removal commits; other sizes and
  every configuration over seeds.
- **Fixtures:** `membership-add-ahead`, `membership-replace`, and
  `membership-replace-joint` traces at seed 0, and a joint plan's run table,
  hand-checked, in `verify`. Every earlier fixture is unchanged.
- **Experiment:** EXP-0036 on the held-out seeds (5200 runs; H0–H8 supported, H9 not).

## Automatic transfer targets (v1.22, implemented)

- **Server rules** (`AutoTransferTest`, scripted peers with latency 1 and a
  timeout of exactly 6, so the window "heard from lately" is 6 ticks; n1 leads
  from t=7; every tick derived by hand):
  - A1: of n2 (match 1), n3 and n4 (match 2), and n5 (none, but within 6 ticks
    of the election), n3 is chosen at t=12, the first after n1 of the two most
    caught up, and gets `TimeoutNow` at t=13; from an inherited log, where every
    next index starts equal, the match index chooses n3 where the next index
    would choose n2;
  - A2: the window at its boundary: asked at t=15, only n3 qualifies, thanks to
    a refusal heard at t=13; asked at t=14, n2 (heard at t=9) still does;
  - A3: a member not heard from counts from the election (n2 at t=12,
    `NO_TARGET` at t=13); each leadership counts afresh (term 3 from t=18
    forgets n2's reply of term 1); a late reply of another term does not count
    (`NO_TARGET` at t=24);
  - the window's length (`theWindowIsTheMinimumElectionTimeout`, a
    `RaftCluster` with timeouts 20–40): n2 crashes at t=60 after its last reply
    reached n1 at t=55; asked at t=75 and at t=90 (past the minimum timeout,
    within the maximum), n1 chooses n3, so a window of the maximum timeout
    would fail it;
  - A4: a learner caught up ahead holds the most but is never chosen; n2, one
    entry behind, is chosen and caught up first;
  - A5: `NOT_LEADER` for a follower, `BUSY` while transferring (and a named
    transfer is refused `BUSY` too) and while a change is pending, `NO_TARGET`
    for a leader that is the only member;
  - A6: the choice is made once: n2, chosen when nobody holds the newest
    entry, stays the target although n3 acknowledges it first; a refused
    client operation names n2 as hint.
- **Property test** (P1): automatic transfers handed every 20 ticks to the
  leader of the moment and every 45 ticks to some server, with a follower
  crashed for 50 ticks and, on even seeds, the leader cut off for 30, jitter
  and loss, in sixteen configurations (PreVote, CheckQuorum, the vote lease,
  with and without snapshots), seeds 1–4: no violation by either monitor, the
  target rule included; every delivered request answered in its tick; starts
  and all three refusals occur.
- **The monitor** (`RaftValuesTest.monitorChecksTransferTargets`, hand-built
  traces): a transfer to itself, and to a spare outside the membership, are
  violations; to a member, or to a server a configuration entry made one, are
  not.
- **Demo** (`HandoverScenarioTest`): at seed 0 `auto` equals `transfer` but
  for its input events, and on seeds 1–12 without jitter in four
  configurations the chosen target is the named one, with leaders other than
  n1 and n5 among them (so the wrap is tested); `down-target` aborts and
  `down-auto` completes, never to the down server, with fewer unavailable
  ticks, at seed 0 (24 against 4) and on seeds 1–8 at jitter 1 in four
  configurations; at seed 38 with 100‰ the leader asked is the leader of the
  asking tick (n4, not L).
- **Laboratory:** `transfer NODE auto` parses, prints back, and needs only its
  node; a recorded automatic transfer replays to the same trace; a non-leader
  refuses it in the trace and a client is refused before anything is
  recorded; the controller needs only a leader and no failed run; the panel's
  control sits in the inspector.
- **Fixtures:** `handover-auto` and `handover-down-auto` traces at seed 0, an
  automatic-transfers plan's run table, and a lab script with automatic
  transfers under the vote lease (where the window alone excludes a crashed
  member that comes first), hand-checked, in `verify`. Every earlier fixture is
  unchanged.
- **Development evidence, not committed:** the planner's fuzz with an oracle
  that recomputes every choice from the trace (11 200 runs, 61 210 choices, 0
  disagreements) and the plan auditor's hostile search (10 000 stories, each
  run twice, 58 140 choices recomputed in the leader's own clock, 0
  disagreements, 0 violations).
- **Experiment:** EXP-0037 on the held-out seeds (9600 runs; H0–H6 supported).

## Message sizes and chunked snapshots (v1.23, implemented)

- **Network** (`BandwidthTest`): with latency 2 and bandwidth 2, loads of 5, 0,
  1, 2, and 16 records sent at t=0 arrive at 4, 2, 2, 3, and 10, in the order
  b0, c1, d2, a5, e16 (no queue: a small message overtakes a large one); a body
  that does not override `payload()` carries 0; with jitter and loss the same
  draws decide the same losses and each delivery is later by exactly
  `floor(p / 3)`; validation and the trace header's `bandwidth=` field.
- **Values** (`SnapshotPartsTest`): records (keys, a client with a session or
  only a floor as one record, registered sessions); slices in that order with
  the header in every part, appended back to the whole, another header or an
  overlap refused; chunk messages print as before when whole; every wither of
  `RaftConfig` keeps the chunk and the anchor; the final-state comparison.
- **Server rules** (`SnapshotTransferTest`, scripted peers with latency 1 and a
  timeout of exactly 6; every tick derived by hand): chunks one at a time and
  resumed from the follower's answer, a heartbeat resending the current one; a
  follower that lost its part; a chunk answer as hearing for CheckQuorum, and
  one of an earlier term not (also for an automatic transfer); the follower's
  assembly (in order, a gap, a duplicate, another snapshot, a crash, a covered
  snapshot, the same index of another term); a transfer kept across a
  compaction; a learner's chunks as progress for an addition, a joint change
  waiting on its slowest learner, and a learner that keeps losing its part
  aborted on time (the high-water mark), whose mark starts again when its match
  index grows, when it is added again after an abort, and in a new leadership
  (three tests from the builder's probe); from the build audit, a chunk answer
  that moves no offset as hearing, the slowest learner's own chunks in a joint
  change, a server caught up ahead keeping its mark, a server removed and added
  again sent the snapshot, and a new leadership anchoring nothing on what an
  older one sent; a new leadership starting from record 0; the anchor (sent, refused then the snapshot, the window closed, reopened
  by a chunk answer); an automatic transfer choosing a member in the middle of
  a chunked install, which then completes or aborts.
- **Clusters:** the plan audit's crash-looping learner (an addition that
  stayed pending without the high-water mark ends at t=463); the property test
  `chunksAnchorsAndBandwidthStaySafeUnderFaults` (64 runs: four PreVote and
  CheckQuorum configurations, thresholds 2 and 5, the anchor off and on, chunks
  of 2, bandwidth 2, a crash, a partition on even seeds, and an automatic
  transfer while the crashed follower catches up): no violation, final states
  included.
- **The monitor:** `theMonitorComparesFinalStates` (an impossible start) and a
  hand-built comparison where a missing session is a different state.
- **Measurement** (`SizesTest`): cluster lines with a bandwidth and a chunk;
  a cluster's bandwidth in each run's conditions; `catch_up_ticks` zero without
  a recovery, missing after a second crash, and ending at the index applied
  when the server recovered and when it restores its own snapshot (hand-built
  traces); a chunk answer in the
  `confirmed` series.
- **Demo** (`CatchUpSizesTest`): records and catch-up of the hand-checked runs
  (881 and 507 records, 5 ticks), the anchor sparing only the second install at
  `T` = 4 and changing nothing at `T` = 8, the wide state's six chunks one
  round trip apart (install at t=333, 40 ticks, 530 records against 958 whole),
  catalog names, the command line (sizes with a bandwidth alone), and lab
  script headers.
- **Fixtures:** `catch-up snapshot=4 anchor=on`, `catch-up wide=on snapshot=8
  chunk=4 bandwidth=2`, and a sizes plan's run table, hand-checked, in
  `verify`. Every earlier fixture is unchanged.
- **Development evidence, not committed:** every committed plan with seeds
  101–200 replaced by 1–100 gives the same tables and charts as the build
  before v1.23; EXP-0038's two plans on seeds 1–100 give the planner's tables
  byte for byte; a sweep of every catalog demo (432) under chunks, the anchor,
  and bandwidth, seeds 1–5 (34 560 runs), raised no exception and no violation
  beyond the drift-lease demos' designed stale reads.
- **Experiment:** EXP-0038 on the held-out seeds (6000 runs, 0 violations):
  HA0–HA5 and HB0–HB7 supported.

## Servers in regions and serializable reads (v1.24, implemented)

- **Network** (`MeshTest`): each link's latency on `abbaa` with far 8 (40 far
  ordered pairs of 72, every link equal to its reverse), later nodes placed with
  the first ones in turn, validation (a placed mesh checked even when its far
  latency equals the near one), a uniform mesh equal to `Topology.fullMesh`,
  and jitter and loss drawing exactly as before on each link whatever its
  latency (the same messages lost, each delivered later by its link's extra
  latency).
- **Server and client** (`SerializableReadTest`, scripted peers with latency
  1): serializable reads answered at once by a follower, a candidate, a new
  leader before its no-op commits, and a transferring leader (with its target
  as hint), and, from the build audit, by a follower that knows no leader, one
  holding part of a chunked snapshot, a spare never added, and a removed
  server; a `read-index` query refused as before; a client that reads home
  first and at the next server after a timeout; the mode's predicates; a stale
  serializable read measured, not a violation, and a wrong value a violation;
  a property test on servers in regions under crashes, partitions, jitter, and
  loss in four configurations.
- **Plans** (`RegionsTest`): cluster lines with regions, columns, cells, tags,
  field order with ADR-0034's bandwidth and chunk, every wither keeping the
  regions, all or none, validation; `far_messages` on a hand-built trace.
- **Demos** (`RegionsScenarioTest`): the far-equals-near equivalence, trace for
  trace, in every readers mode with and without batching; `read_ticks` derived
  by hand per leader and far latency (48f + 192, 64f + 208, 92f + 416,
  92f + 312, 144); the far-8 give-up at t=67, in the tick the grant arrives;
  `far_messages` counted directly; every catalog demo and a chunked wide
  catch-up on a placed cluster; the command line (every Raft demo's trace header
  names its placement) and the lab; scripts that keep their own regions; every
  `LabSetup` wither keeping the regions. `LabClientsTest`: a serializable
  client's home in the read model.
- **Fixtures:** `readers serializable`, `readers follower regions=abbaa
  far=8`, and a regions plan's run table, hand-checked, in `verify`. Every
  earlier fixture is unchanged.
- **Development evidence, not committed:** every committed plan with seeds
  101–200 replaced by 1–100 gives the same tables and charts as v1.23's build;
  EXP-0039's two plans on seeds 1–100 give the planner's tables; the planner's
  sweep of every catalog demo on placed clusters (b.7 of the plan).
- **Experiment:** EXP-0039 on the held-out seeds (6000 runs, 0 violations):
  HA0–HA3 and HB0–HB10 supported.

## Reads that follow what a client has seen (v1.25, implemented)

- **Values** (`SeenTest.seenValuesPrintOnlyWhenTracked`): every message prints
  as before without `seen`, and with it `seen=` (and a success's `index=`) last;
  validation; `RequestId.identity()` drops `seen`, and `compareTo` orders an
  empty one first; every `ClientPolicy` wither keeps it.
- **Server** (`SeenTest`, scripted peers with latency 1): a serializable read
  held until the server has applied what its client saw (a two-step commit, so
  an off-by-one wait shows); a recovered server holding a tracked read and
  answering an untracked one from index 0; a read held before a crash not
  answered after the recovery; a new leader serving a tracked local read by
  ReadIndex (the no-op's commit, then a confirmed round); a transferring leader
  answering a held read with its target as hint; a leader under its lease
  serving a tracked lease read by ReadIndex; a success naming its index only
  for a request that carried `seen`, and a duplicate copy's success naming the
  copy's index; from the build audit, a held read outliving its server's
  step-down, a deposed leader serving a tracked local read below what its
  client saw by ReadIndex (also in a real cluster, `ReadBackScenarioTest`), and
  a keep-alive's success naming its index.
- **Client:** a real `RaftClient` against scripted servers sends the highest
  index any answer gave it, late answers included, never lowers it, and sends
  it with a registered session's keep-alives, retried ones included.
- **Monitor:** hand-built traces of a missed own write, a read that went back
  (from the highest index read or written, not the latest),
  an untracked read (measured, not a violation), a query sent before the
  success it would need, a read answered by an earlier attempt judged by that
  attempt, and an answer linked to its own client's query when another client
  reads too.
- **Property** (`trackingClientsNeverMissWhatTheySawUnderFaults`): tracking
  clients in every read mode, one with FIFO order and a window, on servers in
  regions under a crash of a home, a partition with the leader, jitter, loss,
  and drift beyond a lease bound, in five configurations: no read misses what
  its client saw, and the FIFO client's reads see every write issued before its
  latest acknowledged one.
- **Demos** (`ReadBackScenarioTest`): read times derived by hand per leader and
  far latency (24f + 144, 72f + 48, 96); the far-8 holds at seed 0 (t=62 at n4,
  t=182 at n2 and n3; 101 read ticks); the linearizable modes the same runs,
  line for line, with and without `seen` but for its fields; the command line,
  the lab's policy, a script's header, and every `LabSetup` wither keeping
  `seen`. `ExperimentCommandsTest`: the six catalog names per configuration and
  a `-seen` twin.
- **Fixtures:** `read-back serializable seen=on regions=abbaa far=8` and a seen
  plan's run table, hand-checked, in `verify`. Every earlier fixture is
  unchanged.
- **Development evidence, not committed:** every committed plan with seeds
  101–200 replaced by 1–100 gives the same tables and charts as v1.24's build;
  EXP-0040's plan on seeds 1–100 gives the planner's and the plan auditor's
  tables; the planner's and the auditor's random searches with tracking
  clients (0 bad).
- **Experiment:** EXP-0040 on the held-out seeds (9900 runs, 0 violations):
  H0–H8 supported.

## A time axis in the laboratory (v1.26, implemented)

- **Read model** (`TimeAxisTest`): the lab-session fixture's spans, cuts,
  leaders, sides, description, and text read by hand from its trace (n1
  `F0 0-22 C1 23-26 L1 27-126 F2 127-129 F3 130-200`, the cut n1,n2 at 50–119,
  n5 leading at 71 while n1 still leads term 1 on its side); the axis against
  the view at every tick of the four lab fixtures; marks on the lane of the node
  that noted them (transfers, membership changes, a refusal, clients' done
  marks) and region letters; every kind of mark from fifteen notes, and none for
  other notes; a hand-built trace for the end of each tick (two notes in one
  tick, a crash at tick 0 with no empty span, a partition healed in its tick,
  one replaced by another, a recovery); explicit failures, among them a late
  note that would change no span.
- **Session** (`LabSessionTest`): following a run rewound to t=50 in steps
  applies an action at exactly the tick and ends with the run's trace, view,
  and script; `follow` refuses a later tick than the run's end, an earlier one
  than now, another setup, a session that is not the run's beginning, and a run
  whose next action is past (with its own message); a script with two actions
  at t=0 replays and keeps both when rewound to t=0.
- **Controller** (`LabControllerTest`): a click back keeps the recording, a
  second click back goes from the recording, a click ahead along it and at its
  end gives the same view and script; steps re-execute a recorded crash; a
  negative step, a refused control, and a click to the current tick keep the
  recording (`aClickAtTheCurrentTickChangesNothing`, from the build audit: the
  message stays what it was); an applied control, Rewind 10, and Reset drop it
  and say so; a click back to t=0 keeps the actions there.
- **Panel** (`LabPanelTest`, headless): pixels of lanes, cuts, actions, marks,
  the current tick, the recording faded and the current tick's own column
  plain, at five pixels a tick; a candidate's one tick visible in a compressed
  column; clicks, `tickAt`, the readout (also past a short run's end, and
  `ahead` for a tick of the recording); from the build audit
  (`theAxisEdgesFadeMarksAndLabelTermsAsTheAdrSays`), the readout at the
  recording's last tick and over the lane names, a click on the plot's first
  pixel, a faded mark of the recording, the white line between two spans of one
  status, and a leader's term in its span; an axis as wide as an 800-pixel
  viewport; zoom windows; the layout (the axis
  between the canvas and the event log); the axis's height bounded at ten lanes
  (the panel's preferred height equal with five and eight clients) and the
  frame clamped to the screen.
- **Axis check** (`AxisCheckTest`): lab-session's measures counted by hand
  (27 spans, 22 one tick late, 20 return ticks); the return ticks; a plan's
  table and report with provenance; a plan with drift on its conditions lines;
  the comparison counting each kind of difference it is shown (tick 0 too); the
  jump compared with the run it is given (another run gives 0); the returns,
  driven through `LabController`, counting a view kept from another tick and,
  one at a time, another script, view, or axis to come back to, and leaving the
  run where it was.
- **Fixtures:** `axis` on four lab scripts and `axis-check` on a plan of them,
  checked by hand (and, for the axes, against a derivation from each trace's
  text alone), in `verify`. Every earlier fixture is unchanged.
- **By hand:** the walkthrough under Xvfb clicks the axis back (parity with a
  headless replay of the script's prefix), forward to the end (the same view
  and script), and into a new branch, in three configurations.
- **Development evidence, not committed:** every committed plan with seeds
  101–200 replaced by 1–100 gives the same tables and charts as v1.25's build;
  EXP-0041's plan on seeds 1–100 gives the planner's and the plan auditor's
  tables; three broken `RaftNode` builds show H1 can fail on these runs.
- **Experiment:** EXP-0041 on the held-out seeds (2800 runs, 0 violations,
  0 mismatches over 1 066 800 ticks and 108 800 return points): H0–H3, C1,
  and C2 supported.

## Disks and lost writes (v1.27, implemented)

- **The server, against scripted peers** (`DiskTest`, every link latency 1, a
  disk of 3): a follower's reply waits for its sync (t=2 writes, t=5 sync, t=6
  arrival; at t=3 without a disk or answering early); a crash before the sync
  loses the three writes and the reply, one at the sync's own tick scheduled
  earlier loses them too, one after it nothing; a torn crash keeps the prefix
  the disk stream draws (1 of 3, one draw more in the footer); answering early
  forgets what it acknowledged; a lost vote granted twice only when answered
  early; held replies leave in order at one sync; a repeated grant writes
  nothing; a truncation and a snapshot as writes, and a lost configuration
  entry forgotten at recovery; from the build audit
  (`aLeadersInputWaitsForItsSyncToo`), a client command handed to a leader as
  an input joins its unsynced writes and its `AppendEntries` leave only at the
  sync, after the heartbeat held before it.
- **Self-counts** (the plan audit's M1): a server alone in its membership leads
  at its sync (t=9), not at its timeout (t=6), and applies its no-op at the next
  sync (t=12); crashed one tick after it stood, it keeps its term 0, stands
  again, leads term 1 once (t=18), and the monitor reports nothing.
- **Halting** (the plan audit's M2): answering early, a second leader of its
  term and a truncation of an applied entry each halt the server with the
  check's message, its last state note a follower, no timer or send after, and
  through a recovery; persisting first or without a disk, the same states fail
  the run; a leader told to time out and a message from a non-server fail the
  run even answering early. From the build audit
  (`aLostWriteCanReachATransferCheckThatFailsTheRun`): answering early, a
  follower's lost acknowledgement leads its leader to hand over to it while it
  stands for the leader's term, and the `TimeoutNow` check fails the run, a
  limit ADR-0038 names; persisting first, the acknowledgement waits for the sync
  and dies with the crash.
- **The disk, the monitor, the cluster:** the disk's replay, its refusal of a
  change made without a write, Figure 5.3's rule, and its restore; the monitor
  on hand-built traces (a restored term and vote, a second leader, a leadership
  of a term again, a torn restore, a halt); a crashed server's log and snapshot
  index as its disk holds them.
- **Configuration** (the plan audit's M3): the options need a disk; each of the
  thirteen `RaftConfig` withers keeps the disk, its rule, and its tears, and
  given its field's own value returns the same configuration; the command line's
  option paths that apply withers after the disk (a lease bound, the drift and
  sessions demos) keep it; the `lab` command's setup carries it into the
  laboratory and its scripts.
- **A property test:** five servers losing power at once at t=63 (seeds 1–10,
  lost and torn): no violation persisting first, some answering early; a
  one-server cluster and three servers removed down to one member, with crashes
  aimed at every election, persisting first: no violation, and some crashes hit
  a lone candidate whose vote was not yet synced.
- **Plans, metrics, timeline** (`DiskPlanTest`): cluster lines with a disk, its
  refusals and columns; the six disk metrics on a hand-built trace; the timeline
  failing on two leaders unless a write was lost before, a lossless restore
  after the loss keeping the tolerance, and the monitor still reporting the
  split.
- **Demo and command line** (`PowerLossScenarioTest`): the ticks of the
  `power-loss` runs derived from their traces, torn prefixes from the draws,
  the options and their refusals without a disk.
- **Laboratory** (`DiskLabTest`, `LabPanelTest`): the header after the anchor,
  its refusals; the axis's marks for a restore and a halt; nine mark colors.
- **Network** (`DiskStreamTest`): the disk stream keyed by domain 4, counted in
  the footer, refused outside a callback.
- **Fixtures:** three `power-loss` traces and a disk plan's run table, checked
  by hand and equal to the prototype's, in `verify`. Every earlier fixture is
  unchanged (the fixtures' diff adds five files).
- **By hand:** the walkthrough under Xvfb with a disk, persisting first and
  answering early with torn writes and clients: it crashes the leader right
  after a command and finds a `DISK` mark on the axis.
- **Development evidence, not committed:** every committed plan with seeds
  101–200 replaced by 1–100 gives the same tables and charts as v1.26's build;
  EXP-0042's plans on seeds 1–100 give the planner's and the plan auditor's
  tables; the plan audit's search harness, persisting first, finds no bad run.
- **Experiment:** EXP-0042 on the held-out seeds (9000 runs): H0–H4, H6, C1,
  and C2 supported; H5 not supported (one seed's writes cost less than two
  whole syncs each, by group commit).

## Replayable runs from files (v1.28, implemented)

- **The network's record** (`ControlLogTest`, a two-node pinger): calls kept in
  order with consecutive runs merged and a refused control left out; a heal
  given at t=0 for t=2 delivers the note the same heal given at t=2 drops; a
  run that stopped (a budget of 1 against two starts) and a control before the
  start make `controls()` refuse; a run refused for its arguments does not (the
  plan audit's m2); events and draws by domain counted by hand (link 1, node 2,
  clock 1, disk 2 for one seeded pair).
- **The setup** (`ClusterSetupTest`): a cluster with a client and a spare
  keeps its setup, operations handed later stay inputs, `RaftCluster.of` builds
  the same trace, a cluster from given logs has none, spares given in reverse
  order are kept sorted, and setups no cluster has are refused.
- **The file** (`RunFileTest`, 13 cases): the tiny run's first 16 lines and its
  trace; read back (also with `\r\n`) and replayed to a match, its digest form
  too; every control and input kind's line, the laboratory's ten equal to
  `LabAction.line()`; every option with the lab header's key and order, and
  clients with every field; strict refusals, each with its line (one byte
  changed, `chronos-run/2`, `prevote=off`, `seed=00`, two runs in a row, a
  control before the latest run, a resealed trace line, a missing `java=`,
  and more); resealed lab headers in another form; files that could not run
  (unknown nodes, a partition of every node, no member, a home that is not a
  server); a replay compared on its end, events, and draws; a replay that
  differs (the line, the digests, a stop) and the build that wrote it; a
  control given ahead against the replay at its tick (the vote requests at t=25
  delivered in one and dropped in the other); what the laboratory opens; what
  has no line; and a command with a character outside ASCII digested as UTF-8.
- **Commands** (`RunCommandsTest`): `record` of a script (15 calls, 606 trace
  lines) replays as `script` prints it; a plan's runs recorded one file each,
  numbered in plan order, digest files by default; changed and resealed files
  refused during selection; `replay-check` on the smoke plan (16 rows, the
  `naive_match` column, the M3 columns, and the summary); the plan audit's
  counterexample on the demos' timing (a clock change at t=63 re-times n1's
  heartbeat to t=64; a crash given in the same gap for t=64 comes first in the
  run and after the heartbeat at its tick: `given_ahead` counts it); the
  laboratory's open and save, through `lab FILE.run out=FILE` as the command
  line reads it; and the command lines with their defaults.
- **Laboratory** (`RunLabTest`): a recorded run opens at tick 0 with the rest
  ahead and is followed to its end; Save run hands the whole run, or after a
  branch the session's, to the saver, and a saver's failure becomes the
  message; the button needs a saver. `LabPanelTest` checks the toolbar's rows.
- **Fixtures:** `lab-session.run` and `replicate-seed2.run`, written from class
  directories, and their replays, checked by hand (the trace lines equal
  `lab-session.trace`'s; the replay equals `replicate seed=2`'s output but for
  the trace's name and the last line), in `verify`; and the command line's exit
  status there, 1 for `replicate-seed2-edited.run` (a control changed and
  resealed) and 2 for `replicate-seed2-changed.run` (a byte changed). Every
  earlier fixture is unchanged (the fixtures' diff adds six files).
- **By hand:** the walkthrough under Xvfb saves a run after a click back and
  opens it again as `lab FILE.run out=FILE` does, at tick 0 with the run ahead,
  plain, with clients and a spare, and with a disk, torn writes, and drift.
- **Development evidence, not committed:** every committed plan with seeds
  101–200 replaced by 1–100 (47 plans, 98 730 runs) gives the same 151 tables
  and 379 charts as v1.27's build, and the 13 plans run as committed their 39
  committed tables; EXP-0043's procedure on those runs: every run replays to
  its trace, counts, and metrics, every lab run's derived script too, every one
  of 789 840 one-byte corruptions is refused, the files are identical in two
  JVMs with different locales, and every row equals the planner's (the plan
  auditor re-derived those).
- **Probe:** 98 mutants; every one killed by `test` or `verify` but X9 and B5
  (equivalent) and X14 (harmless); RY5 and B7 by assertions added after it.
- **From the build audit:** a file with its fields in another order, a lone
  carriage return, or a number out of its field's range is refused with its
  line (`RunFileTest.anotherFieldOrderOrANumberOutOfRangeIsRefusedWithItsLine`);
  text is digested as UTF-8 (`textIsDigestedAsUtf8`); a control the run never
  executed is left out of the replay at the controls' ticks
  (`RunCommandsTest.aControlThatNeverRanIsNotReplayedAtItsTick`); `record`
  refuses `scenario=` or `seed=` for a script, an unreadable input, and a
  filter that matches no run, with its usage, before anything runs.
- **From the probe of the integrated code:** a refused clock change leaves
  nothing scheduled (`ClockTest.clockFaultsAreTracedValidatedAndOutliveCrashes`
  runs past its tick). Two earlier mutants (K4, K5) are equivalent since
  `ClusterSetup` repeats their checks.
- **Experiment:** EXP-0043 on every committed plan (98 730 runs, 91 200 on
  the held-out seeds): H1–H4, C1, and C2 supported; every run replayed from
  its file, and 50 690 of the 55 900 runs with a control given ahead differ
  at the controls' ticks (90.7 %), none of the others.

## Laboratory checks (v0.5, implemented)

- **Script format** (`LabScriptTest`): an exact text round trip for every action
  kind and the whole setup header; blank and comment lines; every malformed or
  inconsistent script rejected, with a line number where one applies.
- **Session** (`LabSessionTest`):
  - controls apply at the current tick and are recorded; invalid controls fail
    and are not recorded;
  - **headless parity**: an interactive-style session equals the replay of its
    script, in objects and through the text format, including seeded loss and
    jitter;
  - the run is identical whether it advances 1, 7, or 1000 ticks at a time;
  - rewind re-executes the prefix exactly.
- **Read model** (`ClusterViewTest`): statuses, commit marks, in-flight
  messages and their progress, and the partition side, checked against
  hand-predicted ticks of the default run.
- **UI without a display.**
  - `LabControllerTest` checks selection, enablement, refusals turned into
    messages, rewind, and reset, with no Swing at all.
  - `LabPanelTest` runs on the Event Dispatch Thread. It paints the canvas
    into an image and checks the exact status color at each node center and
    the selection ring. It also checks hit-testing, real button clicks
    (`doClick`), the play timer's one-tick firings, the inspector's table, and
    the layout of a full snapshot.
- **Command line** (`LabCommandsTest`, `CommandLineTest`): script replay text,
  PNG rendering, and argument validation. The `lab` check adapts to whether a
  display exists.
- **Packaged:** `verify` replays `src/test/fixtures/lab-session.script` twice
  and compares the trace with its fixture.
- **Manual, real window:** [`tools/LabWalkthrough.java`](../../tools/LabWalkthrough.java)
  under Xvfb or a real display. It uses the mouse, the keyboard, wall-clock
  Play, screenshots, and a parity verdict
  ([EXP-0010](../06-experiments/EXP-0010-laboratory.md)).

## Experiment checks (v1.0, implemented)

- **Plans** (`ExperimentPlanTest`): an exact text round trip; run order
  (scenario, then conditions, then seed); every malformed or inconsistent plan
  rejected with a line number, including a misspelled `loss=` key.
- **Metrics** (`RunMetricsTest`): hand-checked runs of the default cluster,
  cross-checked against the trace footer's independent counts. They cover a
  missing leader and an uncommitted entry, a recovered node observed last with
  an old term, and equal commands at different indexes.
- **Runner and tables** (`ExperimentRunnerTest`, `ResultTableTest`): plan order,
  run independence (a row does not depend on its neighbors), repeatability,
  unknown scenarios failing before anything runs, empty cells for missing
  values, exact CSV quoting, and summary grouping.
- **Charts** (`BarChartTest`): axis ends, bar geometry, pixels of bars,
  whiskers, and background, label shortening, and validation. All are painted
  headlessly.
- **Commands** (`ExperimentCommandsTest`, `CommandLineTest`): the scenario
  catalog, lab scripts taking each run's conditions, the report's files and
  provenance line, chart data, and the committed plans and presentation
  scripts still parsing.
- **Packaged:** `verify` runs the smoke plan (`experiment-smoke.plan`) twice and
  compares the CSV with `experiment-smoke.csv`.
- **By hand:** revision reading and source digests, plus injected
  architecture violations ([EXP-0012](../06-experiments/EXP-0012-experiment-runner.md)).

The utility compiles tests against only main classes and the JDK. It packages a
standalone JAR and checks all seventeen packaged runs (ten demos, one with PreVote,
one with PreVote and CheckQuorum; the smoke experiment's run and timeline tables;
a cluster plan's run table; the `client` demo in three modes and a client plan's
run table), in separate JVM runs, against committed fixtures under
`src/test/fixtures/` (line endings normalized), twice each.

## Checking that tests can fail

A passing suite is weak evidence if it would also pass with a bug. The 2026-10-20
audit injected one deliberate defect at a time into a scratch copy (a manual
mutation probe) and checked that some test failed. That found an untested budget
off-by-one. Repeat the probe when a contract changes; record it as an experiment
([EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md)). It is an
audit technique, not part of `verify`, and a handful of mutants is not exhaustive.

Finite tests increase confidence; they do not prove Raft correct for every execution.
Property-based or bounded state-space checks may be added once state/events are
explicit, and must identify bounds. Throughput benchmarks are later work and must
not be inferred from passing unit tests or download/build wall time.

CI should execute the same local foundation checks and expose reports. A workflow
file existing is not evidence of a successful hosted CI run.

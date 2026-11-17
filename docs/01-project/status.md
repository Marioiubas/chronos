---
title: "Current implementation and verification status"
type: reference
status: verified
created: 2026-10-17
updated: 2026-11-17
tags: [chronos]
---

# Current implementation and verification status

**Current configuration: pure Java, JDK-only.**
- v0.1 scheduler: complete.
- v0.2 virtual network: complete (fixed latency; seeded jitter and loss, v0.2.1).
- v0.3 Raft elections and heartbeats: complete.
- v0.4 Raft log replication, recovery, partitions, and client commands: complete.
- v0.5 Swing/AWT laboratory: complete.
- v1.0 experiment runner, datasets, charts, and presentation drafts: complete
  (the end of the original roadmap).
- v1.1 PreVote: complete, chosen by the owner after v1.0.
- v1.2 CheckQuorum: complete, chosen by the owner after v1.1.
- v1.3 time-series metrics: complete, chosen by the owner with v1.2.
- v1.4 cluster size and Raft timing in plans: complete, chosen by the owner
  after v1.3.
- v1.5 client retries with deduplication: complete, chosen with v1.4.
- v1.6 timing beyond the heartbeat ratio (latency in cluster lines): complete,
  chosen by the owner after v1.5.
- v1.7 read-only queries with several clients: complete, chosen with v1.6.
- v1.8 leadership transfer: complete, the first of four milestones the owner
  chose after v1.7.
- v1.9 snapshots and log compaction: complete, the second of the four.
- v1.10 membership changes: complete, the third of the four.
- v1.11 client features: complete, the last of the four.
- v1.12 session expiry: complete, the first of six milestones the owner chose
  after v1.11.
- v1.13 lease-based reads with clocks that drift: complete, the second of the
  six.
- v1.14 availability under message loss: complete, the third of the six.
- v1.15 membership controls in the laboratory: complete, the fourth of the
  six.
- v1.16 one probe round for many reads: complete, the fifth of the six.
- v1.17 FIFO client order as an option: complete, the last of the six.
- **Chosen next** (2026-10-24): the eleven backlog candidates, in order, as
  v1.18 to v1.28.
- v1.18 clocks, continued: complete, the first of the eleven.
- v1.19 sessions, continued: complete, the second of the eleven.
- v1.20 availability with client load: complete, the third of the eleven.
- v1.21 membership, continued: complete, the fourth of the eleven.
- v1.22 transfers to an automatic target: complete, the fifth of the eleven.
- v1.23 message sizes and chunked snapshots: complete, the sixth of the
  eleven.
- v1.24 servers in regions, and serializable reads at a near server:
  complete, the seventh of the eleven.
- v1.25 reads that follow what a client has seen: complete, the eighth of
  the eleven.
- v1.26 a time axis in the laboratory: complete, the ninth of the eleven.
- v1.27 disks and lost writes: complete, the tenth of the eleven.
- **v1.28 replayable runs from files: complete**, the last of the eleven, and
  verified on Java 25 (2026-11-17; final revision in
  [verification](verification.md)). No milestone is chosen after it.

Application, tests, build/package utility, architecture check, and vault checker use
only the standard JDK.

| Area | Current implementation | Observed verification (Temurin 25.0.4.1+1) |
|---|---|---|
| Scheduler | `(time, sequence)` order, bounded drain, `Throwable` freeze, `runUntil(horizon)` | Tests pass at `6e9483a` |
| Randomness | Project-owned `SplitMix64`; keyed streams per link and per node | Published vectors reproduced |
| Network | Topology, messages, seeded jitter/loss, named timers, `draw`, typed `Observation`s; crash, **recovery**, **partitions** (delivery-time rule), **client input**; **a clock per node** (a rate per thousand of true time, timers in the node's own ticks) and the `ClockChanged` fault (ADR-0024); **seeded drift**: `NetworkConditions.maxDriftPerMille` and `driftClocks`, one rate per named clock drawn before the start from its own stream, traced at t=0 (ADR-0029); **message sizes and a bandwidth**: `MessageBody.payload()` (records, 0 by default) and an opt-in `NetworkConditions.bandwidth` that delays a message by `floor(records / bandwidth)` ticks, with no draws and no queue (ADR-0034); **servers in regions**: `Mesh` (one latency within a region, another between two, the same both ways; nodes after the named ones placed with the first ones in turn; without regions exactly `Topology.fullMesh`; ADR-0035); **a disk stream per node** (`NodeContext.drawDisk`, SplitMix64 domain 4, created at a node's first draw and counted in the footer's draws; ADR-0038); trace schema 4 | Facility, fault, seeded, and clock tests passed |
| Raft | `RaftNode` (Figure 2, and chapter 4's single-server changes and joint consensus): elections, heartbeats, replication with consistency check and conflict-only truncation, current-term commit with a no-op, ordered apply, recovery, command rejection; client requests with per-client sessions (ADR-0016) and `RaftClient` (three retry modes); **read-only queries, `LOCAL` or ReadIndex with an echoed probe round** (ADR-0018), and clients that mix reads and writes; opt-in PreVote (`RaftConfig.preVote`: a pre-candidate role, the voter's lease rule; ADR-0012); **opt-in CheckQuorum** (`RaftConfig.checkQuorum`: a `quorum` timer every `electionTimeoutMin`, step-down in the same term; ADR-0013); `RaftCluster` wiring; `RaftInvariants` trace and final-log monitors, including "a pre-candidate keeps its term", "a node leads a term at most once", "a request runs at most once per incarnation", **"a read's value matches the log; a ReadIndex read is never stale"** (`Reads`), "a transferring leader appends nothing" (ADR-0019), and **the snapshot rules: taken at the applied index, the term of the applied entry, apply order and exactly-once across a snapshot, final logs with offsets** (ADR-0020); leadership transfer: `TransferLeadership` input, refusals with the target as hint, `TimeoutNow` once the target is caught up, the target's election without a pre-vote, abort after the minimum timeout; `Transfers` decides each transfer's outcome; **since v1.22, a target the leader chooses** (ADR-0033): `AutoTransfer`, the most caught-up member it heard from (an `AppendReply` or, since v1.23, a `SnapshotReply` of its term) within the minimum election timeout, ties to the first after it, chosen once and then a named transfer; `AutoTransferRejected` (`NOT_LEADER`, `BUSY`, `NO_TARGET`); the monitor's rule that a transfer goes to another member of the leader's latest membership; **opt-in snapshots** (`RaftConfig.snapshotThreshold`): a durable key-value `Snapshot` with the sessions, absolute indexes over an offset log, `InstallSnapshot` for a peer that needs compacted entries, recovery from the snapshot; **membership changes** (ADR-0021): `AddServer` and `RemoveServer` inputs, a configuration entry used as soon as it is stored, majorities over members only, a learner caught up in rounds, the entry appended after a commit in the leader's term, a leader removing itself, spares (`RaftCluster.withSpares`), the opt-in vote lease (`RaftConfig.voteLease`) with a transfer flag on `RequestVote`, snapshots that keep the configuration, and the monitor over each node's membership; **client features** (ADR-0022): a `ClientPolicy`, a window of operations in flight with a retry timer per slot, an acknowledged floor in `RequestId` and in each server's `Sessions` (kept in snapshots), follower reads through `ReadIndex` and `ReadIndexReply` (one request at a time, batching, the `readindex` timer), and the monitor's linearizability check over follower reads; **session expiry** (ADR-0023): `RegisterClient` and `RegisterReply`, sessions numbered by their registration's index, entries stamped with the leader's tick when `RaftConfig.sessionTimeout` is above 0, expiry just before each entry applies (`SessionExpired`), the expired answer, a client `SessionPolicy` (keep-alives, stop or register again), snapshots that keep registered sessions, and the monitor's session checks; **lease reads** (ADR-0024): an opt-in `RaftConfig.leaseBound` that needs the vote lease or PreVote, a lease from the start of the latest round a majority echoed for `electionTimeoutMin × 1000 / bound` of the leader's ticks, `ReadMode.LEASE` answered at once under the lease or else by ReadIndex, the lease given up on a transfer, and entries stamped with the later of the leader's reading and the previous entry's time; since v1.18, with a lease bound, every server refuses a `RequestVote` while it hears from a leader and a server that recovers counts its restart as contact (ADR-0024, corrected), and `RaftCluster` drifts its servers' clocks, never its clients' (ADR-0029); **read batching** (ADR-0027): an opt-in `RaftConfig.batchReads`, one probe round outstanding at a leader, the reads it serves meanwhile (its own queries and followers' requests) waiting for the next round, the read index fixed when a read is served, and the outstanding round judged again against the membership before a read waits; **FIFO client order** (ADR-0028): an opt-in `ClientPolicy.fifo` for exactly-once clients, `after` in `ClientRequest` and `RequestId` (`identity()` and `predecessor()`), a leader that holds a write until it has the write it names, in its log or its state machine (`RequestHeld`), appends the held writes behind it with one broadcast, and refuses them on a step-down or a transfer, a client that completes a write only on a success of its current session, and the monitor's FIFO check per incarnation; **sessions, continued** (ADR-0030): a registered session keeps its registration's number and its latest index, a registration copy opens nothing while its session is open, `SessionPolicy.retried` (one number per registration, retried keep-alives that hold the floor through refusals), the opt-in `RaftConfig.maxSessions` that evicts the least recently used session, `RaftNode.peakSessions`, and the monitor's registration and eviction rules; **joint consensus as an opt-in input** (ADR-0032): `JointChange`, C_old,new with a majority of each half for every decision (votes, pre-votes, commitment, CheckQuorum, ReadIndex confirmations, the lease), then C_new, any leader leaving a committed joint configuration, every change and transfer refused while joint or while the leader's own configuration entry is uncommitted, and the monitor's joint transitions; **a catch-up ahead of a change** (`CatchUp`): a learner with no rounds and no deadline, kept by a later addition, forgotten with the leadership; **since v1.23** (ADR-0034): messages sized in records (`AppendEntries` its entries, `InstallSnapshot` its snapshot's keys, clients, and registered sessions), **opt-in chunks** (`RaftConfig.snapshotChunk`: one chunk in flight per peer, resumed from the follower's `SnapshotReply`, a started transfer keeping its snapshot, the follower's part in memory and lost in a crash, a chunk's answer of the leader's term counted as hearing for CheckQuorum and the automatic transfer, and as a learner's catch-up progress past its high-water mark), **an opt-in anchor** (`RaftConfig.snapshotAnchor`: an `AppendEntries` anchored at the snapshot instead of the snapshot for a follower already sent its last entry in this term, with no refusal since, heard from within the minimum election timeout), and **the monitor's final-state check** (servers that applied through the same index hold the same state machine); **since v1.24, serializable reads** (ADR-0035): `ReadMode.SERIALIZABLE`, answered at once by any server in any role from its own state machine with the index it applied and its hint, possibly stale, exempt from the linearizability check (`ReadMode.linearizable()`), sent home first by the client (`ReadMode.readsAtHome()`, `ClientPolicy.readingAt(server, mode)`); **since v1.25, reads that follow what a client has seen** (ADR-0036): an opt-in `ClientPolicy.seen`, a client that keeps the highest index any answer gave it and sends it as `seen` on every query, write, and keep-alive (`ClientQuery.seen`, `ClientRequest.seen`, kept in `RequestId.seen`), a success to a request that carried it naming its entry's index (`ClientReply.index`), a serializable read held at a server that has applied less until it has, a local or lease read below it served by ReadIndex (`QueryHeld`), and the monitor's rule for tracking clients (no read below an own write acknowledged, or an answer heard, before the query was sent; `Reads.Before`); **since v1.27, an opt-in disk** (ADR-0038): `RaftConfig.diskDelay`, `persistLater`, and `tornWrites`; a package-private `Disk` that records each change to the term and vote, the log, a truncation, or a snapshot as a write, durable at a `sync` timer `diskDelay` of the server's ticks after its first unsynced write, checked at every sync against the state in memory; a crash that loses the unsynced writes or keeps a prefix drawn from the disk stream (`DiskRestored`); persisting first, a `Gate` context that holds every send while writes are unsynced, a leader that counts itself only for entries its disk holds (§10.2.1), and a candidate that counts its own vote only once synced (chapter 8, p. 113); answering early, a halt (`Halted`) at two named checks only, every other failure failing the run; `RaftCluster` reporting a crashed server's log and snapshot index as its disk holds them; and the monitor checking a restored server from its disk's term and vote, with a halt a violation | Scripted-peer, cluster, scenario, and monitor tests passed ([EXP-0009](../06-experiments/EXP-0009-raft-replication.md); membership: [EXP-0025](../06-experiments/EXP-0025-membership-changes.md); client features: [EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md); session expiry: [EXP-0027](../06-experiments/EXP-0027-session-expiry.md); lease reads: [EXP-0028](../06-experiments/EXP-0028-lease-reads.md); read batching: [EXP-0031](../06-experiments/EXP-0031-one-round-for-many-reads.md); FIFO order: [EXP-0032](../06-experiments/EXP-0032-fifo-client-order.md); PreVote: [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md), [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md); CheckQuorum: [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md), [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md)) |
| Laboratory (v0.5) | `visualization`: `LabSession` (controls at the current tick, recorded), `LabScript` (`chronos-lab/1`, with `transfer NODE TARGET` since v1.8 (**`transfer NODE auto`** since v1.22) and a `snapshot=N` header field since v1.9, `leasevote=on` since v1.10, `clients=N reads=MODE window=W` since v1.11, `expiry=T` since v1.12, `lease=B` and `clock NODE RATE` since v1.13, `spares=N` and `add NODE SERVER`, `remove NODE SERVER` since v1.15, **`fifo=on`** since v1.17, **`drift=D`** since v1.18, **`maxsessions=N`** since v1.19, with clients and a timeout, **`bandwidth=B`, `chunk=C`, and `anchor=on`** since v1.23, **`regions=LETTERS far=TICKS`** and `reads=serializable` since v1.24, **`seen=on`** since v1.25, with clients, **`disk=D persist=later torn=on`** since v1.27, the last two only with a disk), `ClusterView` read model (absolute indexes and the snapshot index; a `ClientView` per client, with its session; each node's clock and a leader's lease; **each server's membership, the committed one, and which servers are outside the membership that counts**); `ui`: Swing window that owns its components (Transfer here since v1.8; a snapshot row in the inspector since v1.9; clients as squares under the ring, and their operations in the inspector, since v1.11; a session row, and "session expired" under a client that stopped, since v1.12; clock and lease rows and a Set clock control since v1.13; **Add to cluster and Remove from cluster, a members row, and a dashed ring for a server outside the membership** since v1.15; **Transfer (auto) in the inspector, below them,** since v1.22; **a time axis under the canvas with a readout and zoom, a click on it moving the run to a tick and keeping the run left as a recording ahead** since v1.26, with **`DISK` marks for a restore and a halt** since v1.27), controller without Swing (`goTo`, `axis()`, `aheadTo()` since v1.26); `LabSession.follow` and `TimeAxis` since v1.26 | Parity, script, read-model, controller, and headless Swing tests; real window under Xvfb ([EXP-0010](../06-experiments/EXP-0010-laboratory.md)) |
| Experiments (v1.0, v1.3, v1.4, v1.6) | `experiment`: `ExperimentPlan` (`chronos-experiment/1`, optional `series` and `cluster` lines, a cluster's optional latency, snapshot threshold, **session timeout**, **bound on open sessions**, since v1.23 **bandwidth** and **snapshot chunk**, since v1.24 **regions and the latency between two**, and since v1.27 **a disk, its rule, and its tears**), `Scenario` (own cluster, minimum size), `ClusterShape`, 14 run `Metric`s computed from the trace plus optional client, read, transfer, snapshot, membership, session and load, expiry, lease, rounds, **fifo**, **clocks**, **retention**, **sizes**, **places** (`far_messages`, `first_leader`, v1.24), **seen** (`missed_own_writes`, `backward_reads`, `held_reads`, v1.25), and **disk** (`syncs`, `writes_lost`, `double_votes`, `split_terms`, `lost_commits`, `halts`, v1.27) groups (`metrics` lines; a plan keeps the set it measures; `lease_overlaps`, `clock_spread`, and `first_leader_rank` since v1.18; the five retention metrics since v1.19), conditions lines with an optional **`drift=D`** (all or none; a `drift` column after `loss`, ADR-0029), `Timeline` (6 `Series` at every tick, among them **`confirmed`**, which replays deliveries, and since v1.20 **`committing`**, which replays the available leader's applies of client commands of its own term; since v1.27 a tick with two available leaders after a lost write has none, election safety being left to the monitor; 6 `TimeMetric`s, **`unconfirmed_ticks`** only in plans with `series confirmed`, **`stalled_ticks`** and **`longest_stall`** only in plans with `series committing`), `ExperimentRunner` (one execution, three tables, cluster columns only when clusters vary), `ResultTable` (CSV, summaries, `rowsWhere`); `chart`: `BarChart`, `LineChart`; `app`: scenario catalog (demos on any size they make sense on, and `script:PATH`), provenance from the JAR manifest | Plan, shape, metric, timeline, runner, table, chart, and command tests; smoke fixtures (run and timeline tables), a cluster fixture, a latency fixture, **a confirmed timeline fixture**, and **a committing timeline fixture**; probes ([EXP-0012](../06-experiments/EXP-0012-experiment-runner.md); v1.3, v1.4, and v1.6 in [verification](verification.md)) |
| Demos and commands | `flood`, `raft`, `replicate`, `partition minority-leader\|majority-leader`, `stale-leader`, `client at-most-once\|at-least-once\|exactly-once`, `stale-read local\|read-index`, `handover transfer\|crash\|lost-target\|auto\|down-target\|down-auto`, `catch-up [wide=on]`, `membership add\|remove\|remove-leader\|add-ahead\|replace\|replace-joint`, `pipeline WINDOW [fifo=on]`, `readers read-index\|follower\|serializable`, **`read-back read-index\|follower\|serializable [seen=on]`**, `sessions stop\|reregister [retried=on] [maxsessions=N]`, **`drift lease\|read-index RATE [clock=leader\|followers]`**, since v1.27 **`power-loss writes\|election`**, `ordering`; `lab` (with `clients=N reads=MODE window=W`, `expiry=T`, `lease=B`, `spares=N`, **`fifo=on`**, **`seen=on`**, and **`maxsessions=N`** with clients and `expiry=T`), `script FILE`, `render FILE PNG`, since v1.26 **`axis FILE`** and **`axis-check PLAN [DIR]`**, since v1.28 **`record SCRIPT FILE.run`**, **`record PLAN DIR [scenario=NAME] [seed=N]`**, **`replay FILE.run\|DIR`**, **`replay-check PLAN [DIR]`**, and the lab's **`out=FILE`** and **`lab FILE.run`**; `experiment PLAN`, `timeline PLAN`, `report PLAN DIR`; `prevote=on\|off`, `checkquorum=on\|off`, `snapshot=ENTRIES`, `leasevote=on\|off`, `expiry=TICKS`, `lease=BOUND`, **`batchreads=on\|off`**, since v1.18 **`drift=PER_MILLE`**, since v1.23 **`bandwidth=RECORDS`**, **`chunk=RECORDS`**, and **`anchor=on\|off`**, since v1.24 **`regions=LETTERS far=TICKS`**, and since v1.27 **`disk=TICKS`**, **`persist=first\|later`**, and **`torn=on\|off`** for the Raft demos and `lab` | Eighty-one packaged runs (ten demos, one with PreVote, one with PreVote and CheckQuorum; the smoke experiment's run and timeline tables; a cluster plan's run table; the `client` demo in three modes; a client plan's run table; a latency plan's run table; the `stale-read` demo in two modes; a reads plan's run table; the `handover` demo's `transfer` and `lost-target`; a transfers plan's run table; the `catch-up` demo with and without snapshots; a snapshots plan's run table; the `membership` demo's three variants, and `remove` with the vote lease; a membership plan's run table; a lab script with clients; the `pipeline` demo with windows 1 and 4; the `readers` demo in both modes; a clients plan's run table; the `sessions` demo in both variants; an expiry plan's run table; the `drift` demo's lease reads at rates 1000 and 100; a lease plan's run table; a confirmed plan's timeline table; a lab script with a spare added and a member removed; **the `readers` demo in both modes with `batchreads=on`; a rounds plan's run table; **the `pipeline` demo with FIFO order at window 4, without jitter and at seed 1 with jitter 2; a FIFO plan's run table**; **the `drift` demo with the followers at 4000, and at rate 1000 under drift 300; a clocks plan's run table**; **the `sessions` demo with retried clients under a bound of four; a retention plan's run table**; **a committing plan's timeline table**; **the `membership` demo's `add-ahead`, `replace`, and `replace-joint`; a joint plan's run table**; **the `handover` demo's `auto` and `down-auto`; an automatic-transfers plan's run table; a lab script with automatic transfers under the vote lease**; **the `catch-up` demo with `snapshot=4 anchor=on`, and `wide=on snapshot=8 chunk=4 bandwidth=2`; a sizes plan's run table**; **the `readers` demo's `serializable` mode, `follower` on servers in regions `abbaa` with far 8, and a regions plan's run table**; **the `read-back` demo's `serializable` mode with `seen=on` on `abbaa` at far 8, and a seen plan's run table**; **the time axis of four lab scripts, and an axis-check table**; **the `power-loss` demo's `writes` persisting first and answering early, its `election` answering early at seed 1, and a disk plan's run table**; **the replays of a lab run's file and of a demo run's digest file**) matched fixtures twice; since v1.28 `replay` exits 1 on a resealed file whose control was changed and 2 on a file with a changed byte |
| Experiment records | [EXP-0002](../06-experiments/EXP-0002-majority-partition.md) (80-run partition sweep); [EXP-0011](../06-experiments/EXP-0011-loss-and-elections.md) (150 runs, loss 0–300‰); [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md) and [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md) (PreVote before and after, 160 and 300 runs); [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md) and [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md) (CheckQuorum, 240 and 600 runs); [EXP-0017](../06-experiments/EXP-0017-stale-leader-time.md) and [EXP-0018](../06-experiments/EXP-0018-availability-under-loss.md) (time series, 160 and 600 runs, with timeline and series tables); [EXP-0019](../06-experiments/EXP-0019-timing-and-size.md) (five clusters, 1800 runs); [EXP-0020](../06-experiments/EXP-0020-client-retries.md) (client retries, 480 runs); [EXP-0021](../06-experiments/EXP-0021-window-and-ratios.md) (the window against the ratios, two plans, 2000 runs); [EXP-0022](../06-experiments/EXP-0022-stale-reads.md) (stale reads and ReadIndex, 960 runs); [EXP-0023](../06-experiments/EXP-0023-leadership-transfer.md) (leadership transfer before maintenance, two plans, 3600 runs); [EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md) (snapshots for a server that recovers far behind, 1500 runs); [EXP-0025](../06-experiments/EXP-0025-membership-changes.md) (a removed server left running, and adding over distance, two plans, 3200 runs); [EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md) (writes in flight and follower reads, two plans, 1800 runs); [EXP-0027](../06-experiments/EXP-0027-session-expiry.md) (session expiry with a client cut off, 1800 runs); [EXP-0028](../06-experiments/EXP-0028-lease-reads.md) (lease reads against ReadIndex as a cut-off leader's clock slows, 3000 runs); [EXP-0029](../06-experiments/EXP-0029-confirmed-under-loss.md) (a confirmed leader under loss, 2000 runs, with timeline and series tables); [EXP-0030](../06-experiments/EXP-0030-lab-membership-replay.md) (membership changes recorded in the laboratory, replayed on other seeds, 600 runs); [EXP-0031](../06-experiments/EXP-0031-one-round-for-many-reads.md) (one probe round for many reads, 1200 runs); [EXP-0032](../06-experiments/EXP-0032-fifo-client-order.md) (FIFO client order, 2400 runs); [EXP-0033](../06-experiments/EXP-0033-clocks-continued.md) (clocks continued, 4800 runs); [EXP-0034](../06-experiments/EXP-0034-sessions-continued.md) (sessions continued, 10 800 runs; RB3 not supported); [EXP-0035](../06-experiments/EXP-0035-commands-that-commit.md) (commands that commit, 6000 runs); [EXP-0036](../06-experiments/EXP-0036-catch-up-ahead-and-joint-consensus.md) (catch-up ahead and joint consensus, 5200 runs; H9 not supported); [EXP-0037](../06-experiments/EXP-0037-automatic-transfer-target.md) (transfers to a target the leader chooses, 9600 runs); [EXP-0038](../06-experiments/EXP-0038-message-sizes-and-chunked-snapshots.md) (message sizes, chunks, and the anchor, 6000 runs); [EXP-0039](../06-experiments/EXP-0039-servers-in-regions.md) (servers in regions and serializable reads, 6000 runs); [EXP-0040](../06-experiments/EXP-0040-reads-that-follow-what-a-client-has-seen.md) (reads that follow what a client has seen, 9900 runs); [EXP-0041](../06-experiments/EXP-0041-time-axis.md) (the time axis against the view, and the way back, 2800 runs); [EXP-0042](../06-experiments/EXP-0042-disks-and-lost-writes.md) (disks: the rule, lost writes, and the cost, 9000 runs); [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md) (every committed plan's runs replayed from files, 98 730 runs) | Committed datasets under `docs/06-experiments/data/` regenerate byte for byte; 0 violations in every row (each control arm repeats an earlier dataset row for row) |
| Tests | Explicit runner, 788 registered cases | 788 passed, 0 failed; v1.28, v1.27, v1.26, v1.25, v1.24, v1.23, v1.22, v1.21, v1.20, v1.19, v1.18, v1.17, v1.16, v1.15, v1.14, v1.13, v1.12, v1.11, v1.10, v1.9, v1.8, v1.7, v1.6, v1.5, v1.4, v1.3, v1.2, and v1.1 probes in [verification](verification.md); v1.0 probe in [EXP-0012](../06-experiments/EXP-0012-experiment-runner.md); v0.5: 48/48 ([EXP-0010](../06-experiments/EXP-0010-laboratory.md)); v0.4: 127/127 ([EXP-0009](../06-experiments/EXP-0009-raft-replication.md)) |
| Build tooling | `verify` = build, test, `check-architecture`, docs, packaged-run fixtures; the JAR manifest records the commit and a source digest; `tools/LabWalkthrough.java` for a real display | `verify` exit 0 (see [verification](verification.md)) |
| Architecture rules | Deterministic rules for `core`/`simulation`/`network`/`consensus`/`experiment`/`visualization`; AWT rules for `ui` and `chart` | 111 deterministic and 13 AWT sources passed; injected violations rejected |
| GitHub | [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private | Work branch `claude/blissful-gates-63nq3i`, pushed under the user's standing authorization |
| Hosted CI | Foundation CI (Temurin 25) | Not running: account Actions spending-limit/payment block |
| Presentation | Draft deck outline with speaker notes, figure commands, live-demo plan, rehearsal checklist, defense questions | Figures regenerated; live-demo steps replayed through `LabController`. Not rehearsed by the student |
| Run files (v1.28) | `network.Control` and `SimulatedNetwork.controls()` (the driver's calls in order), `StreamDraws`; `consensus.ClusterSetup` (`RaftCluster.setup()`, `of`); `app.RunFile` (`chronos-run/1`, strict reading, replay by re-execution) and `RunCommands` (`record`, `replay`, `replay-check`); the laboratory's `lab FILE.run`, `out=FILE`, and Save run ([ADR-0039](../05-decisions/0039-replayable-runs-from-files.md)) | Tests and four fixtures in `verify`, with the exit status of a mismatching and a refused file; walkthroughs under Xvfb; [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md) (every run of every committed plan replayed from its file, 98 730 runs) |
| Future | None chosen: v1.28 is the last of the eleven milestones chosen after v1.17 (see the [backlog](../99-claude/backlog.md) and the [roadmap](roadmap.md)) | — |

## What v1.28 does

Complete and verified (2026-11-17; gate in [verification](verification.md)).
Design:
[ADR-0039](../05-decisions/0039-replayable-runs-from-files.md).
- **A correction first** (B27-m2, pre-existing): the laboratory's toolbar takes
  as many rows as its buttons need, so with no leader a longer clock label no
  longer hides Send to selected on a row the toolbar did not show. The window
  packed at t=0 keeps its size; `render` pictures, 1 280 pixels wide and
  narrower than the toolbar's row, now show that row.
- **A run's inputs as data.** The network keeps every call its driver makes
  after the start, in order: runs to a tick (two in a row are one) and the six
  controls with the tick they take effect, given at the latest run's tick; it
  counts the events its runs processed and the draws by stream domain. A
  cluster keeps how it was built (`ClusterSetup`) and builds the same cluster
  from it; the laboratory builds its cluster that way too.
- **The file** (`chronos-run/1`): the run's name, the build, the setup (a lab
  header or the generic lines), the calls, the end, events, and draws, and the
  trace or its SHA-256, sealed by the SHA-256 of the file. Reading is strict:
  the file's SHA-256 first, then every line in its one written form, with its
  line number on every refusal; a resealed edit is refused where it breaks the
  form (a lab header in another order, a control on an unknown node, a setup
  that builds no cluster) or shown by the replay as a mismatch, unless it
  changes nothing the run does.
- **Commands:** `record SCRIPT FILE.run` (with the trace), `record PLAN DIR
  [scenario=NAME] [seed=N]` (each run, with the trace's SHA-256 alone;
  `trace=full|digest` chooses), `replay FILE.run|DIR` (the run built again from
  the file's data alone, no scenario code; exit 0 for a match, 1 for a mismatch,
  2 for a refused file), `replay-check PLAN [DIR]` (EXP-0043's measures).
- **The laboratory:** `lab ... out=FILE` adds Save run to the inspector (the
  recording ahead if a click back left one, else the session's run), and `lab
  FILE.run [out=FILE]` opens a run the laboratory wrote at tick 0 with the rest
  ahead, after checking that its script replays to the recorded trace.
- **The given tick.** Replayed at their own ticks, as the trace's lines show
  them, the controls give another run wherever one was given two or more ticks
  ahead, or one tick ahead beside a control for the tick it was given at (a
  clock change that re-times a timer, then a crash for the next tick): the file
  keeps the order of the calls, from which the given tick follows.
- **Earlier output:** with the feature unused nothing changes: every earlier
  fixture is unchanged (the fixtures' diff adds six files), and every plan
  committed at the build's base (47 plans, 34 with seeds 101–200 replaced by
  1–100 and 13 as committed; 98 730 runs per jar) gives the same 151 tables and
  379 charts with this build as with v1.27's build; the 13 plans run as
  committed also equal their 39 committed tables.
- **Evidence.** Tests with every value derived by hand or read from a trace
  (the network's record on a two-node pinger, the tiny run's file line by line,
  every control's line, strict refusals each with its line, a heal given ahead
  that delivers what the same heal at its tick drops, and the plan audit's
  counterexample: a clock change at t=63 re-times a heartbeat to t=64, ahead of
  which a crash given in the same gap for t=64 sits in the run and behind which
  it sits at its tick); four fixtures checked by hand and the command line's
  exit status in `verify`; walkthroughs under Xvfb in three configurations.
  EXP-0043's procedure on development seeds (98 730 runs of the 47 plans): every
  run replayed to its trace, counts, and metrics, and every lab run's derived
  script (16 850) too; 789 840 of 789 840 one-byte corruptions refused; files
  identical in two JVMs with different default locales and time zones, and all
  matching in a third; every replayed run table equal to the base build's, and
  for the 13 plans run as committed to the committed one; no run without a
  control given ahead differs at the controls' ticks (42 830), 50 668 of the
  55 900 with one do (90.6 %). EXP-0043 on the held-out seeds (98 730 runs,
  from the pre-registration `e5eea6e`): the same, every hypothesis and control
  supported, 50 690 of the 55 900 runs with a control ahead differing at the
  controls' ticks (90.7 %).
- **Probe.** 98 single-edit mutants (the plan's 66, the plan audit's 23, and
  nine of the builder's: the toolbar's rows and wrap, M1's rule, M2's three
  checks, M3's column, m2): 92 killed by `test` first by the test meant for
  them, one by another test, one (`replay` exiting 0 on a mismatch) by
  `verify`'s exit-status check; two survivors (RY5, a stopped replay that may
  match, and B7, a wrap one gap early) are killed by two stronger assertions
  added after the probe; X9 and B5 are equivalent and X14 harmless (B5 once a
  control the run never executed is left out of the replay at the controls'
  ticks, the build audit's fix). The build audit's eleven: one survived, killed
  by an assertion in its fix (`c83ec08`); it also had the reader refuse any
  other field order and an out-of-range number (`afacea9`) and `record` refuse a
  wrong selection before it runs (`233de41`). The probe of the integrated code
  (in [verification](verification.md)): 106 of 109 new mutants killed, the same
  three surviving; of 1743 earlier ones, three that v1.27 killed survived, two
  equivalent and one killed by an assertion added after it (`c93a94b`).
- **Not yet:** a log of a run's events that re-drives one node, replay across
  builds as a promise, failed runs as files, `out=` on the demos, and opening a
  demo's run in the laboratory.

## What v1.27 does

Complete and verified (2026-11-16; gate in [verification](verification.md)).
Design:
[ADR-0038](../05-decisions/0038-disks-and-lost-writes.md).
- **An opt-in disk on every server** (`disk=TICKS`): the term and vote, log
  entries, truncations, and snapshots change in memory at once, and each change
  is also a write that becomes durable only at a sync, `TICKS` of the server's
  own clock after its first unsynced write; one sync covers every write made by
  then. Every sync checks that the writes describe the state in memory exactly.
- **A crash** keeps what was synced and loses the rest, or with `torn=on` keeps
  a prefix of the unsynced writes drawn from the server's own disk stream
  (SplitMix64 domain 4); the recovered server starts from that and notes
  `DiskRestored`. The cluster reports a crashed server's log and snapshot index
  as its disk holds them.
- **The rule** (Figure 3.1; the default with a disk, `persist=first`): a server
  sends nothing while it has unsynced writes, and what it sends leaves, in
  order, at the sync; a leader counts itself toward a commit only for entries
  its disk holds (§10.2.1), and a candidate counts its own vote only once its
  disk holds it (the plan audit's M1: a server alone in its configuration
  otherwise led on a term a crash could take back). **Answering early**
  (`persist=later`) is the hazard: a server that then meets one of two states
  Raft rules out ("Two leaders in term", "Refusing to truncate committed
  entry") halts (`Halted`); every other failure fails the run in every mode.
- **Checked and measured:** the monitor checks a restored server from its disk's
  term and vote, and counts a halt as a violation; `metrics disk` (`syncs`,
  `writes_lost`, `double_votes`, `split_terms`, `lost_commits`, `halts`);
  cluster lines end with `disk=TICKS [persist=first|later] [torn=on|off]`; the
  timeline leaves election safety to the monitor after the first lost write.
- **Shown:** the `power-loss writes|election` demo (every server loses power at
  once, right after the third write is applied or the first leader is
  observed, back 20 ticks later), its catalog names in the eight
  configurations, three golden traces and a plan fixture; the options on every
  Raft demo, `lab` (its setup now carries them), lab scripts, and the
  walkthrough, which with a disk crashes the leader and checks for a `DISK`
  mark on the time axis.
- **Earlier output:** without `disk=` nothing changes: every earlier fixture is
  unchanged (`verify`; the fixtures' diff adds five files), and every plan
  committed at the build's base (44 plans, 31 with seeds 101–200 replaced by
  1–100 and 13 as committed; 89 730 runs per jar) gives the same 145 tables and
  330 charts with this build as with v1.26's build; the 13 plans run as
  committed also equal their 39 committed tables.
- **Evidence.** Scripted-peer tests with every tick derived by hand (among them
  the lone candidate that leads only at its sync and keeps its term through a
  crash, each named halt, and a failure that still fails a run answering
  early); the demo's ticks derived from its traces; a property test persisting
  first under power cuts, a one-server cluster, and three servers removed down
  to one member; a persist-first search with the plan audit's harness
  (4 700 stories persisting first, among them membership churn down to one
  member: no bad run; its 4 700 answering early halted 26 times, all at the two
  named checks, and never failed); EXP-0042's plans on development seeds (9000 runs: 0 violations in the 4 200
  persisting first; lost commits in 0, 65, 100 of 100 `writes` runs at disks 2,
  4, 8 answering early; the tables equal the planner's and the plan auditor's);
  the walkthrough under Xvfb with a disk, persisting first and answering early.
  EXP-0042 on the held-out seeds (9000 runs): the same, H0–H4 and H6
  supported; H5 not supported, since group commit let one seed's writes share a
  sync, 3 ticks under the bound of `2·disk` per write.
- **Probe.** 95 single-edit mutants (the plan's 68, the plan audit's 18, one
  per M1 edit, the halt's catch widened back to every failure, a plain
  exception at each named check, and four of the builder's): all 95 killed by
  `test`, 94 first by the test meant for it and one (DK7, the replay keeping an
  old vote) by another disk test, as in the plan's and the audit's probes; none
  needed `verify`, none equivalent. The build audit's twelve: two survived
  `test` and `verify` and one `test` (an input at a leader skipping the hold,
  timer callbacks skipping it, the summary's `lost=` naming servers that lost
  nothing); two cases kill them (`c78541a`). It also found a third check a lost
  write can reach answering early, which fails the run (`857c21e`, a limit in
  ADR-0038).
- **Not yet:** recovery that knows it lost data (a new identity, abstaining from
  votes, recovery from replicas), corruption and latent sector errors, the
  leader's parallel write, a disk that writes at a rate or reorders, a lab
  control that cuts every server's power at once, and showing a halted server
  as stopped in the laboratory.

## What v1.26 does

Complete and verified (2026-11-10; gate in [verification](verification.md)).
Design:
[ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md).
- **A time axis in the laboratory,** under the cluster canvas and above the
  event log: a row of the recorded actions; a lane per server colored by its
  status at the end of every tick (leader with its term, candidate,
  pre-candidate, follower, down), its region letter in its label; a network row
  with the partitions; a lane per client; marks for a closed list of notes
  (transfers, membership changes, snapshots, held writes and reads, refusals,
  operations done or abandoned, sessions); a ruler, and the current tick as a
  black line. A readout under it describes the tick under the pointer (`ahead`
  in front of a tick of the recording ahead). It shows the whole run (at least
  100 ticks) or, zoomed, 20, 40, 80, ... ticks around the current one; a crowded
  pixel column is drawn followers first and candidates last, so a one-tick
  election stays visible. The event log and the script show six rows instead of
  nine; beyond ten lanes the axis scrolls, and the window is clamped to the
  screen.
- **The model is headless:** `visualization.TimeAxis`, built from the run's
  trace and recorded actions only, by ADR-0014's end-of-tick rule, as spans of
  one status and term, cuts, actions, and marks; `axis FILE` prints it as text
  (`chronos-axis/1`).
- **A click moves the run to a tick.** Back: the session is re-executed to the
  tick, as ADR-0010's rewind, and the run it left is kept as a recording ahead,
  drawn faded. Step, +10, Play, and a click ahead re-execute the recording's
  actions at their ticks (`LabSession.follow`) until its end, which drops it;
  without a recording a click ahead runs the run on. A control the session
  records, Rewind 10, and Reset drop the recording and say so. Clicks are never
  recorded: the script is the session's, so parity and the script format are
  unchanged; without a click there is never a recording.
- **`axis-check PLAN [DIR]`** runs every run of a plan of lab scripts one tick
  at a time and compares the axis with the view at every tick and the run with
  its replay in one jump; from every 25th tick, every action's tick, and the
  tick before it, the laboratory's own controller goes back, steps once along
  the recording, and clicks the run's end. EXP-0041 registers it.
- **Earlier output:** nothing in `core`, `simulation`, `network`, `consensus`,
  or `experiment` changed; every earlier fixture is unchanged (`verify`); and
  every plan committed at the build's base (43 plans, 30 with seeds 101–200
  replaced by 1–100 and 13 as committed; 86 930 runs per jar) gives the same
  143 tables and 329 charts with this build as with v1.25's build; the 13 plans
  run as committed also equal their 39 committed tables.
- **Probe.** 69 single-edit mutants (the plan's 52, the plan audit's 12, and
  five of the builder's): 67 killed by `test`, each by the test meant for it;
  X2 (a tie between two leaders of one term, which election safety excludes)
  equivalent; B5 (the axis comparison on the way back) killed after its
  arguments were split (`a841a65`), with two more mutants of the same line.
  The build audit's ten survived `test` and `verify`; three cases kill eight of
  them (`2228ed7`), the window's clamp is exercised by a walkthrough on a
  1366x768 screen, and the return check's step is equivalent for a correct
  controller.
- **Evidence.** The axis of four lab fixtures read by hand from their traces
  (and derived again from each trace's text alone), the axis against the view at
  every tick of the fixtures, every kind of mark, edge cases of the end of a
  tick, `follow` in steps and its refusals, the controller's recording (kept,
  followed, dropped), pixels of the canvas at five pixels a tick, clicks, the
  readout, zoom, the layout bound at ten lanes, `axis-check`'s measures counted
  by hand, five new fixtures in `verify`, the walkthrough under Xvfb in three
  configurations, and EXP-0041's plan on development seeds (2800 runs: 0
  violations, 0 mismatches over 1 066 800 ticks and 108 800 return points).
  EXP-0041 on the held-out seeds (2800 runs): the same, H0–H3 supported.
- **Not yet:** regions drawn on the cluster canvas and a client's `seen` index
  in the inspector (left for later: neither concerns time), messages on the
  axis, lanes for commit indexes or configurations, saving the recording ahead,
  and snapshots of state for a faster click back.

## What v1.25 does

Complete and verified (2026-11-10; gate in [verification](verification.md)). Design: [ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md).
- **A client option, `seen=on`:** the client keeps the highest log index any
  answer has given it (its own writes' successes and its reads' answers, late
  answers included; never lowered) and sends it as `seen` with every query,
  write, and keep-alive; registrations carry nothing. A success to a request
  that carried it names its entry's index, a duplicate copy's success that
  copy's index. Without the option every message prints as before.
- **Servers:** a serializable read is answered at once only by a server that
  has applied `seen`; otherwise the server holds it until it has (a crash loses
  it; no server timer). A leader serves a local read, or a lease read under its
  lease, below `seen` by ReadIndex instead of answering it at once. Each is
  observed as `QueryHeld`. Read-index and follower reads need no check: their
  read index already covers every index a client can have seen.
- **The monitor:** a read whose query carried `seen` is never served below the
  first execution of a write of its client acknowledged before the query was
  sent, nor below an answer the client had heard by then (`Reads.Before`).
  Writes follow reads by construction (the copy that runs is appended above
  everything committed), so there is no rule for them.
- **With FIFO order** (ADR-0028), a read that follows an acknowledged write
  follows every write issued before that one too.
- **Measurement and demos:** `metrics seen` (`missed_own_writes` and
  `backward_reads` for every client, `held_reads`); the `read-back MODE
  [seen=on]` demo, four clients that write their own key and read it back at
  the server they sit with; six catalog names per configuration
  (`read-back-{read-index,follower,serializable}` and the same with `-seen`;
  488 names in all); `lab … seen=on` and the script header's `seen=on`.
- **Earlier output:** with every option off every earlier fixture is
  unchanged (`verify`), and every plan committed at the build's base (42
  plans, 29 with seeds 101–200 replaced by 1–100 and 13 as committed; 77 030
  runs per jar) gives the same 141 tables and 320 charts with this build as
  with v1.24's build; the 13 plans run as committed also equal their 39
  committed tables.
- **Probe.** 65 single-edit mutants (the plan's 41, the plan audit's 13, and
  one for each remaining `LabSetup` wither): all 65 killed by `test`, each by
  the test meant for it; none equivalent.
- **Evidence.** Scripted-peer tests (a held serializable read, a recovered
  server, a read lost with a crash, a new leader's local read, a transferring
  leader's held read, a lease read below `seen`, successes naming their index),
  a client test (late answers raise `seen`, keep-alives carry it), hand-built
  monitor traces, a property test under faults with tracking clients in every
  read mode, the read-back demo's times derived by hand, two fixtures checked by
  hand, and EXP-0040's plan on development seeds (9900 runs, 0 violations; no
  tracked serializable read missed its own write, where 78 to 100 untracked
  runs of 100 per group did); and EXP-0040 on the held-out seeds (9900 runs, 0
  violations): H0–H8 supported.
- **Not yet:** causal order across clients, reads ordered after a client's own
  writes still in flight, a refusal or a server timer for held reads, and a
  client's index in the laboratory's inspector.

## What v1.24 does

Complete and verified (2026-11-03; gate in [verification](verification.md)).
Design: [ADR-0035](../05-decisions/0035-servers-in-regions.md).
- **Servers in regions (opt-in):** `regions=LETTERS far=TICKS`, always
  together, one lowercase letter per server: two servers in one region are the
  near latency apart (the demos' 2 ticks, or a cluster line's `latency=`), two in
  different regions `far` ticks, in both directions, with `far` at least the
  near latency. Regions have no shape. Without the option every link is built
  by `Topology.fullMesh`, as before.
- **Clients sit with servers:** client `i` with server `((i − 1) mod servers) +
  1` (members only in the lab, whose letters name the members and then the
  spares). In the readers demo the writer sits with n1 and each reader with the
  server it reads at in `follower` mode.
- **Jitter, loss, and bandwidth** compose per link unchanged: a placed run
  loses the same messages as the run without regions and delivers each later by
  its link's extra latency.
- **Serializable reads (opt-in read mode):** the client's home server answers
  at once from its own state machine, whatever its role, with the index it has
  applied and its hint; it asks nobody. The answer may be stale; the monitor
  checks its value against the log at its index and exempts it from the
  linearizability check.
- **Measurement and demos:** `metrics places` (`far_messages`, `first_leader`);
  `regions=… far=…` right after `latency=` in cluster lines (all lines or none);
  every Raft demo and `lab` take `regions=LETTERS far=TICKS`, and lab scripts
  record them after `bandwidth=`; `readers serializable`; the catalog's
  `readers-serializable`; `lab reads=serializable`; report names end with
  `-regions-LETTERS-farF`.
- **Earlier output:** with every option off every earlier fixture is
  unchanged (`verify`), and every plan committed at the build's base (40
  plans, 27 with seeds 101–200 replaced by 1–100 and 13 as committed; 71 030
  runs per jar) gives the same 137 tables and 308 charts with this build as
  with v1.23's build; the 13 plans run as committed also equal their 39
  committed tables. The gate repeats this on the committed datasets.
- **Probe.** 55 single-edit mutants (the plan's 37, the plan audit's 15, three
  for the merge with v1.23): 54 killed by `test`; one equivalent (a
  serializable answer naming the commit index, which equals the applied index
  whenever a query is handled).
- **Evidence.** Hand-derived read times per leader and far latency
  (`RegionsScenarioTest`), scripted-peer tests of serializable answers by a
  follower, a candidate, a new leader, and a transferring leader, a property
  test under faults, every catalog demo on a placed cluster, three fixtures
  checked by hand, and EXP-0039's two plans on development seeds (6000 runs, 0
  violations); and EXP-0039 on the held-out seeds (6000 runs, 0 violations):
  HA0–HA3 and HB0–HB10 supported.
- **Not yet:** asymmetric links, latency that changes during a run, a latency
  matrix or a geometry, a client's own region, placement-aware leadership,
  monotonic reads (since v1.25 for a client with `seen=on`), lease reads at followers, region-aware timeouts, and regions
  drawn in the laboratory.

## What v1.23 does

Complete and verified (2026-10-28; gate in [verification](verification.md)). Design:
[ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md).
- **Message sizes, in records:** every message body has a `payload()`, 0 by
  default; an `AppendEntries` carries one record per entry and an
  `InstallSnapshot` one per key, client (session or floor), and registered
  session of its snapshot. A heartbeat and every reply carry none.
- **An opt-in bandwidth** (`bandwidth=B`, the same on every link): a message of
  `p` records arrives `floor(p / B)` ticks later; no draw, no queue. The trace
  header names it only when set.
- **Opt-in snapshots in chunks** (`chunk=C`, Figure 5.3's offset and done):
  one chunk in flight per peer, the next sent when the follower's
  `SnapshotReply(term, index, received)` says it holds the records before it,
  the current one again with every heartbeat; a transfer keeps its snapshot
  once the follower holds part of it (LogCabin's stash), and one the follower
  holds nothing of takes the latest snapshot. The follower assembles in order,
  in memory, installs with the last chunk as ADR-0020 does, counts every chunk
  as leader contact, and loses the part in a crash. A chunk's answer of the
  leader's term is hearing (CheckQuorum, the automatic transfer's choice, the
  `confirmed` series) and, past a learner's high-water mark, catch-up progress.
- **An opt-in anchor** (`anchor=on`): a leader sends a follower whose next
  entry its snapshot replaced an `AppendEntries` anchored at the snapshot
  instead of the snapshot when it already sent that follower the snapshot's
  last entry in its term, had no refusal since, and heard from it within the
  minimum election timeout; the consistency check decides.
- **The monitor compares final states** in every run: servers that applied
  through the same index hold the same state machine.
- **Measurement and demos:** `metrics sizes` (`records_sent`,
  `snapshot_records`, `catch_up_ticks`); `bandwidth=` and `chunk=` in cluster
  lines; `catch-up wide=on` (a key per write); catalog names `catch-up-wide`,
  `catch-up-anchor`, and `catch-up-wide-anchor`; the options in lab scripts.
- **Earlier output:** with every option off every earlier fixture is
  unchanged (`verify`), and every plan committed at the build's base (38
  plans, seeds 101–200 replaced by 1–100 and the others as committed; 65 030
  runs per jar) gives the same 127 tables and 253 charts with this build as
  with the build before v1.23; the 13 plans run as committed also equal their
  39 committed tables. No `violations` cell changed with the final-state
  check. The gate repeats this
  on the committed datasets.
- **Evidence.** Scripted-peer tests with every tick derived by hand, a property
  test under faults (with an automatic transfer during a chunked install), the
  plan audit's crash-looping learner, three fixtures checked by hand (at seed 0
  the anchor leaves one install where there were two; the wide state's six
  chunks install at t=333), and EXP-0038's two plans on development seeds
  (6000 runs, 0 violations); and EXP-0038 on the held-out seeds (6000 runs, 0
  violations): HA0–HA5 and HB0–HB7 supported.
- **Not yet:** bytes; links that queue; a bandwidth per link or per sender;
  several chunks in flight; a partial snapshot kept across a crash; a snapshot
  policy by size.

## What v1.22 does

Complete and verified (2026-10-27; gate in [verification](verification.md)). Design:
[ADR-0033](../05-decisions/0033-automatic-transfer-target.md).
- **A new input, `AutoTransfer()`:** a request to transfer leadership with
  no target named. The leader chooses the target once, when it accepts the
  request; from then on the transfer is ADR-0019's named transfer to that
  member (`TransferStarted` names it; catch-up, one `TimeoutNow`, the abort,
  the refusals with the target as hint, the lease given up, held writes
  refused, the flagged `RequestVote`).
- **"Most caught-up", exactly:** among the other members of the leader's
  latest membership that it heard from lately (an `AppendReply` of its own
  term, a refusal included, within the minimum election timeout of its own
  clock; a member not heard from yet in this leadership counts from the tick
  it became leader), the one with the highest match index. Ties go to the
  first such member after the leader in server order, wrapping around: the
  server the handover demo names. Learners and the leader are never chosen.
- **Refusals,** observed as `AutoTransferRejected`: `NOT_LEADER`; `BUSY`
  exactly when a named transfer would be busy; `NO_TARGET` when no member
  qualifies.
- **The monitor** checks every transfer, named or chosen: its target is
  another member of the leader's latest membership (without memberships,
  another node).
- **Demos, plans, laboratory:** `handover auto` (EXP-0023's maintenance, the
  leader choosing), `handover down-target` and `handover down-auto` (the
  server after the leader crashes at the maintenance tick; two minimum
  election timeouts later the leader of that tick is asked to transfer to it,
  or to choose), each a catalog scenario in all eight configurations; a
  **Transfer (auto)** control in the inspector, below the membership
  controls, and a script line `transfer NODE auto`.
- **No vote rule changed.** The §4.2.3 rule has been in the code since v1.10
  (the opt-in vote lease with the transfer's flag, ADR-0021, corrected in
  v1.18); EXP-0037 measures transfers under it.
- **Earlier output:** every earlier fixture is unchanged (`verify`), and
  every plan committed at the build's base (34 plans, seeds 101–200 replaced
  by 1–100 and the others as committed; 55 430 runs per jar) gives the same
  107 tables and 233 charts with this build as with the build before v1.22,
  EXP-0023's and EXP-0030's among them; the 13 plans run as committed also
  equal their 39 committed tables. The gate repeats this on the committed
  datasets.
- **Evidence.** Scripted-peer tests with
  every tick derived by hand (the match index rather than the next index,
  ties after the leader, the window at its boundary and counted from the
  election, afresh in each leadership, refusals counting and replies of other
  terms not, learners never chosen, each refusal, the choice kept while
  another member catches up first); a cluster case that pins the window to
  the minimum election timeout; a property test of automatic transfers under
  faults in sixteen configurations; four fixtures checked by hand (at seed 0
  `auto` repeats `transfer` but for its input line; with n2 down, the named
  transfer aborts with 24 unavailable ticks and the chosen one hands over to
  n3 in 4); and EXP-0037 on the held-out seeds (9600 runs): H0–H6 supported.
- **Not yet:** a preference beyond the log and recent contact (load, place);
  a target chosen again during the transfer or after an abort; a leader that
  transfers on its own.

## What v1.21 does

Complete and verified (2026-10-27; gate in [verification](verification.md)). Design:
[ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md).
- **Catching a server up ahead of its change.** A new input,
  `CatchUp(server)`: a leader replicates its log to a server that is not a
  member, as a non-voting learner, with no rounds and no deadline, until a
  configuration entry makes it a member or the leader stops leading. An
  `AddServer` or a joint change for such a learner keeps what it already
  holds, so ADR-0021's first round can end at once. ADR-0021's rounds, bound,
  and abort are unchanged; an aborted addition no longer forgets a learner
  caught up ahead. A step-down or a crash forgets it.
- **Joint consensus, opt-in by input** (Ongaro 2014, §4.3). A new input,
  `JointChange(target)`: any change of membership in one step. The leader
  catches every new server up together, in ADR-0021's rounds; appends
  C_old,new, whose decisions (votes, pre-votes, commitment, CheckQuorum,
  ReadIndex confirmations, the lease) need a majority of C_old and a majority
  of C_new; and once C_old,new has committed with an entry of its term,
  appends C_new. Any leader whose latest configuration is a committed
  C_old,new appends C_new, also one that inherited it. A leader outside C_new
  steps down once C_new commits. While the latest configuration is joint,
  every other change and every transfer is refused, and while a leader's own
  configuration entry is uncommitted, every change and every transfer. A
  joint change cannot be abandoned: once C_old,new is appended, nothing
  commits until a majority of C_new can be reached.
- **Single-server changes stay the default** and are untouched: `AddServer`
  and `RemoveServer` run exactly as before, and nothing that existed before
  v1.21 sends the new inputs.
- **The monitor** allows a configuration entry into a joint membership only
  from the leader's own simple one, out of it only to its incoming half, after
  the same waits as before, and judges leader legitimacy and the final logs
  by a majority of each half.
- **Three demo variants:** `membership add-ahead` (the leader of t=60 is
  asked to catch the spare up, the leader 100 ticks later to add it),
  `membership replace` (two of three members replaced by two spares in four
  single-server steps, additions first), and `membership replace-joint` (the
  same in one joint change); in both replacements a removed server is shut
  down the tick after its removal commits. Each is a catalog scenario in all
  eight configurations.
- **Earlier output:** every earlier fixture is unchanged (`verify`), and
  every plan committed at the build's base (32 plans, seeds 101–200 replaced
  by 1–100 and the others as committed) gives the same 100 tables and 205
  charts with this build as with the build before v1.21; the 13 plans run as
  committed also equal their committed tables.
- **Evidence.** Scripted-peer tests with
  every tick derived by hand (among them a candidate that wins only with both
  majorities, an heir that appends C_new for a change it did not start, and
  a learner caught up ahead that makes an addition ready at once); a cut
  where the leader's side holds all of C_new but no majority of C_old, in three
  configurations (it answers no lease read beyond its earlier lease, no
  ReadIndex read, and steps down under CheckQuorum); a property test of 1056
  joint changes under faults in 22 configurations; four fixtures checked by
  hand (at seed 0 the ahead addition commits 4 ticks after its request, and
  the replacement takes 24 ticks in four steps and 12 in one joint change);
  and [EXP-0036](../06-experiments/EXP-0036-catch-up-ahead-and-joint-consensus.md)
  on the held-out seeds (5200 runs): H0–H8 supported, H9 not (one run's last
  write was answered after the run's end).
- **Not yet:** durable learners (a catch-up that survives a leader change);
  laboratory controls and script lines for either input (the laboratory shows
  a joint membership's members as one set); learners that serve reads;
  overlapping changes; a way back from a C_old,new that cannot commit.

## What v1.20 does

Complete and verified (2026-10-27; gate in [verification](verification.md)). Design:
[ADR-0031](../05-decisions/0031-commands-that-commit.md).
- **A third availability series, `committing`.** It is 1 at the end of a
  tick when the available leader (ADR-0014) has, within the minimum election
  timeout, applied a client command of its own current term. A leader
  applies an entry of its term exactly when it commits it, so the timeline
  reads commits from `EntryApplied`. No-ops, configuration entries,
  registrations, and keep-alives do not count, nor do entries of earlier
  terms a new leader commits underneath its own. A duplicate a session
  ignores counts: the entry committed. What a node committed is forgotten on
  a new term and on a crash.
- **`stalled_ticks` and `longest_stall`,** ticks without a committing leader
  after the first committing tick and the longest such stretch, only in
  plans that name `series committing`; missing for a run that never
  commits. Every other timeline table keeps its columns.
- **How the three series relate:** `committing` and `confirmed` are never
  above `available`. A recent commit implies `confirmed` when the entry was
  appended within the window and the membership has not changed since; a
  commit can outlast the replies it rested on (development seed 45 at 300‰,
  t=109). `confirmed` does not imply `committing`: that gap is what EXP-0035
  measures.
- **Load as data:** eight lab scripts in `docs/06-experiments/data`, a
  client handed a write every 10 or 5 ticks in EXP-0029's four
  configurations (`writes-every-10*.script`, `writes-every-5*.script`), with
  a window as large as the number of writes. The laboratory's client is
  unchanged: under loss a retry timeout moves its guess, so some writes go to
  a follower first, and a write whose answer was lost is appended again.
- **The series changes nothing in Raft, the client, the network, the trace,
  the laboratory, or the demos.** A test checks the coupling it reads: at the
  end of every tick of writer runs at 300‰ every up server has applied
  exactly its commit index.
- **Earlier output:** every earlier fixture is unchanged (`verify`), and
  EXP-0029's plan on development seeds 1–100 gives the same tables and
  charts with this build as with the build before v1.20.
- **Evidence:** hand-built traces derived by hand (among them a commit that
  outlasts its replies: committing at t=18–27, confirmed only at 18–19), the
  writers at seed 0 (committing from t=36 and t=31 to t=400) and at seed 45
  at 300‰, a timeline fixture checked by hand (the replicate demo's 87
  stalled ticks after its last command), and
  [EXP-0035](../06-experiments/EXP-0035-commands-that-commit.md) on the
  held-out seeds: every hypothesis supported (6000 runs).
- **Not yet:** a series of writes held at the leader (stalls of writes that
  reached it, apart from writes that never did); a client that retries at
  the leader a refusal named; jitter, other cluster sizes, drift, and other
  write intervals under load.

## What v1.19 does

Complete and verified (2026-10-26; gate in [verification](verification.md)). Design:
[ADR-0030](../05-decisions/0030-sessions-continued.md).
- **Before ADR-0030, a correction of the floor** (below, under v1.12): a
  keep-alive's number holds the floor a client's writes carry until a
  success answers it or the server it went to refuses it.
- **Registrations not run twice, while their session is open.** A registered
  session keeps the number of the registration that opened it. A
  registration entry whose client and number match an open session's opens
  nothing: it is applied as a duplicate, counts as activity in that session,
  and its leader answers with that session. Once the session has expired or
  been evicted, a later copy opens another; a copy sent before the answer
  arrived can open one its client never uses.
- **`SessionPolicy.retried`:** every attempt of one registration carries the
  number of the first, and a keep-alive is retried like an exactly-once
  write (timer `keepalive-retry`, the client's retry timeout, to the hint
  after a refusal and to the next server after the timeout, one at a time).
  A success makes the leader that applied it the client's guess. A retried
  keep-alive's number holds the floor through refusals, until a success or
  the session's loss.
- **An LRU bound** (§6.3): `RaftConfig.maxSessions`, 0 for none. Each
  registered session keeps the index of its latest applied entry. A
  registration that would open one session too many first evicts the open
  session with the lowest latest index (`SessionExpired[..., evicted=true]`),
  after any expiry by time at that index. Indexes never tie and need no
  clock. Snapshots keep each session's registration number and latest index
  (`n7#4:1-5@119 last=12`). Implicit sessions are not bounded.
- **Checked:** a registration opens a session only while none it opened is
  open on that node and is a duplicate only while one is, alike on every
  node; an eviction comes only just before a registration that opens a
  session and takes the least recently used; every node removes the same
  sessions before an index, each evicted or expired by time alike.
- **Measurement:** `metrics retention` adds `duplicate_registrations`,
  `sessions_evicted`, `sessions_peak`, `sessions_lost`, and
  `keepalive_retries`. `registrations` counts the registrations that opened a
  session and `sessions_expired` includes evictions; both are unchanged for
  every earlier run.
- **Plans, command line, laboratory:** `maxsessions=N` after `expiry=T` in
  cluster lines (all or none; a `max_sessions` column), refused in a plan
  where no scenario's clients register; `sessions stop|reregister
  [retried=on] [maxsessions=N]`, with or without `expiry=T`; the catalog's
  `sessions-stop-retried` and `sessions-reregister-retried` in every
  configuration; `maxsessions=N` in `lab`, lab scripts, and the walkthrough
  with clients and `expiry=T`. Every other Raft demo refuses
  `maxsessions=N`, since its clients do not register. Lab clients keep
  ADR-0023's rules.
- **Earlier output:** without `retried=on` and `maxsessions=N` every earlier
  fixture is unchanged (`verify`); EXP-0027's plan on development seeds
  1–100 gives the same rows before and after.
- **Evidence:** unit tests derived by hand (among them seed 9's copy:
  `registrations` 7 → 6 with one copy; the bound of four at seed 0, whose
  golden master evicts n8, n7, and n9 at indexes 16, 22, and 27), a property
  test over crashes, partitions, snapshots, a bound, a timeout, and loss
  (256 runs, no violation), and
  [EXP-0034](../06-experiments/EXP-0034-sessions-continued.md) on the
  held-out seeds: 12 of 13 hypotheses supported. RB3 was not: at a bound one
  below the clients, a late first election (seed 164, jitter 1) made a live
  client the least recently used without any loss.
- **Not yet:** retried keep-alives for lab clients; a leader that answers a
  registration copy from its state machine instead of appending it;
  registrations remembered after their session is gone; a bound on implicit
  sessions.

## What v1.18 does

Complete and verified (2026-10-24; gate in [verification](verification.md)). Design:
[ADR-0029](../05-decisions/0029-clocks-continued.md).
- **Before ADR-0029, a correction of ADR-0024's voters' rules** (below, under
  v1.13): with a lease bound every server refuses a `RequestVote` while it
  hears from a leader, whatever the vote rule, and a server that recovers
  counts its restart as leader contact.
- **Seeded drift on every server's clock.** `NetworkConditions` gains a drift
  D (0 to 999 per thousand, 0 by default). Before the start each server draws
  one rate, uniformly from 1000 − D to 1000 + D, from its own keyed stream
  (seed, clock domain 3, node). A rate other than 1000 is traced at t=0 as a
  `CLOCK` line; the header ends with `drift=D`; the draws count in the
  footer. Without drift nothing is drawn or traced.
- **Clients keep exact clocks:** the monitor dates a read's start by its
  client's own reading, so a client clock that drifts would make it report a
  stale read that was not one.
- **A fast follower's clock:** `drift lease|read-index RATE clock=followers`
  changes, at the cut, the clock of every server except the cut-off leader.
  The fault now scales the clock it finds (RATE/1000 of its rate, rounded
  down, at least 1); with exact clocks that is RATE, as before. A rate the
  drift could push beyond 4000 is refused before anything runs. The catalog
  adds `drift-MODE-followers-RATE` for 1100, 2000, and 4000.
- **Where a lease starts is unchanged:** "counted from the first reply" is
  unsafe in both readings, and ADR-0024's limit "safe but shorter than it
  could be" is corrected.
- **Measurement:** `metrics clocks` adds `lease_overlaps` (lease answers sent
  after the trace recorded a newer leader), `clock_spread` (fastest over
  slowest server clock per thousand at the end of any tick), and
  `first_leader_rank`. A stale lease read stays the violation it was.
- **Plans, command line, laboratory:** `conditions jitter=J loss=L drift=D`
  (all lines or none; a `drift` column after `loss`, `-dD` in line-chart
  names, the drift in bar labels); `drift=D` for every demo but `flood` and
  for `lab`; `drift=D` in a lab script's header.
- **Earlier output:** without drift and `clock=followers` every earlier
  fixture is unchanged (`verify`).
- **Evidence:** unit tests derived by hand (among them the demo at seed 0
  with the followers at 4000: n5 leads term 3 at t=96, after n1's lease ended
  at t=93; 2 reads under the lease, 11 fallbacks, 0 stale), golden masters
  checked by hand, and
  [EXP-0033](../06-experiments/EXP-0033-clocks-continued.md) (4800 runs, all
  nine hypotheses supported): inside the bound no stale read or overlap;
  drift up to 900 broke no lease by itself, and elections picked the fastest
  clock in 43% and 64% of runs at drift 300 and 900; fast followers broke the
  promise once, with no stale read, and cost the next leader its lease.
- **Not yet:** a client's clock that drifts; rates that wander; a stale read
  from fast followers alone, which the demos' timing cannot produce below 5000
  per thousand.

## What v1.17 does

- **FIFO client order as an option** (ADR-0028; Ongaro 2014, §11.1.2). An
  exactly-once client with `fifo=on` names, with each write it sends, the
  current number of the write it issued just before while that one has no
  success (`after=` in `ClientRequest` and in the entry's `RequestId`). A
  window of 1 never names one, so it behaves exactly as before.
- **The leader holds a write back** until it has the write it names: an entry
  for it in its log after the snapshot, in any term, or a record in its state
  machine (it ran, or lies below its session's floor). Appending a request
  appends the writes held behind it, then broadcasts once. Held writes are
  volatile: refused with no hint on a step-down, with the target on a
  transfer, lost in a crash. The leader has no timer for them; the client's
  retries bring the missing write.
- **The client:** registering again, it resends its outstanding operations in
  the order it issued them; it completes a write only on a success of its
  current session (a success from the old session is ignored, only with FIFO
  order).
- **Checked:** the monitor requires a node incarnation to run a request that
  names a predecessor only after it ran that predecessor, itself or through a
  snapshot it loaded.
- **The demo:** `pipeline WINDOW fifo=on`; the catalog adds `pipeline-1-fifo` to
  `pipeline-8-fifo` in the eight configurations; the summary adds `fifo=on`
  and `held=N`.
- **Measurement:** `metrics fifo` adds `held_writes`, the write copies leaders
  held back. `reordered_writes` measures the order itself.
- **The laboratory:** `fifo=on` on the command line and in the script header
  gives the clients FIFO order; a hold shows as a `RequestHeld` note in the
  event log.
- **Earlier output:** a client without FIFO order, and a FIFO client with a
  window of 1, print and behave exactly as before, so every earlier fixture
  and committed dataset is unchanged.
- **Evidence:** property tests under jitter, loss, a leader crash, a
  partition, and a session expiry (0 reordered writes, 0 violations); golden
  masters at seed 0 and at seed 1 with jitter 2 (five holds, checked by hand);
  EXP-0032 (2400 runs, all seven hypotheses supported): no FIFO run
  reordered; in every loss-free pair a FIFO run held a write exactly where its
  twin without FIFO order reordered, and was otherwise the same run; the price
  without loss was at most 8 ticks.
- **Not yet:** reads ordered after a client's own earlier writes (since v1.25
  for a client with `seen=on`, ADR-0036); with a
  session timeout near a request's round trip, a FIFO client may lose session
  after session before its oldest write runs.

Design: [ADR-0028](../05-decisions/0028-fifo-client-order.md).

## What v1.16 does

- **One probe round for many reads** (ADR-0027; Ongaro 2014, §6.4). With
  `batchreads=on` a leader keeps one probe round outstanding. A read it serves
  meanwhile (its own `READ_INDEX` query, a `FOLLOWER` query it serves itself,
  a `LEASE` query without a lease, or a follower's read-index request) waits;
  when the outstanding round is confirmed, one round starts for every read
  that waited.
- **A round starts after its reads were served:** a waiting read never gets
  the number of a round already sent, whose echoes may answer heartbeats sent
  before it arrived. The read index is fixed when a read is served, in both
  modes.
- **Before a read waits** the leader judges the outstanding round again
  against its current membership, which may have shrunk to the leader alone.
- **Off by default.** Off, the code runs the same operations in the same
  order, so every earlier fixture and committed dataset is unchanged.
- **Measurement:** `metrics rounds` adds `probe_rounds`, the distinct
  (leader, term, round) the leaders sent. With a lease bound it counts
  broadcasts, not read rounds.
- **The demos:** every Raft demo and `lab` take `batchreads=on`; the catalog
  has `readers-read-index-batchreads` and `readers-follower-batchreads` in the
  eight configurations, `-batchreads` after the configuration's suffixes.
- **Golden masters at seed 0:** in `read-index` mode 6 rounds instead of 36,
  332 read ticks instead of 288, and 472 messages at the busiest server
  instead of 976; in `follower` mode 12 rounds instead of 18 and 632 read
  ticks instead of 600.
- **A fix on the way** (found by the planning pass, ADR-0018 corrected in
  place): a server that refuses an `AppendEntries` of an earlier term no longer
  echoes its probe round. Rounds count from 1 again after a crash, so such an
  echo could reach the same server leading a later term and confirm a round,
  or extend a lease, it never confirmed. No committed plan reaches it.
- **Evidence (EXP-0031, 1200 runs, all nine hypotheses supported):** the
  control reproduced EXP-0026's readers rows; at jitter 0 every held-out seed
  gave the values derived by hand (`read-index`: 36 → 6 rounds, 504 fewer
  messages at the leader, 44 more read ticks); a batching leader was lighter
  and faster than follower reads in every loss-free pair.
- **Not yet:** a leader whose membership shrinks to itself answers the reads
  waiting at that moment only when the next read arrives, with or without
  batching.

Design: [ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md).

## What v1.15 does

- **Spares in the laboratory** (ADR-0026): `spares=N` adds servers after the
  members and before the clients, outside the initial membership with an
  empty log. A script or command line without it means what it meant before.
- **Two script lines,** `add NODE SERVER` and `remove NODE SERVER`, hand
  `AddServer` or `RemoveServer` to the named server, which refuses visibly if
  it does not lead. Like `transfer`, a line records who was asked, so a
  replay hands the same input to the same server.
- **The window:** Add to cluster and Remove from cluster beside Transfer here,
  for the current leader; the inspector's members row; a dashed ring and a
  legend entry for a server outside the leader's membership, or the committed
  one when nobody leads.
- **The read model** carries each server's membership and the committed one;
  the window asks it which servers are outside and never reads Raft state.
- **Every earlier fixture and committed dataset is unchanged;** a script with
  spares runs only on its own number of members.
- **Evidence (EXP-0030, 600 runs):**
  - replayed on 100 held-out seeds, both recorded changes applied in 22, 21,
    and 19 runs, the seeds whose first leader was n1; every other change was
    refused visibly, and none was left half done;
  - without the vote lease the removed server deposed the leader two or three
    times in every loss-free run with both changes; with it, one leader held.
- **Not yet:** a server created in the window (spares exist from the start),
  and a line that hands a change to whoever leads.

Design: [ADR-0026](../05-decisions/0026-lab-membership-controls.md).

## What v1.14 does

- **A second availability series, `confirmed`** (ADR-0025). The timeline now
  replays deliveries: an `AppendReply` (success or refusal) or a granted
  `VoteReply` delivered in the receiver's current term means it heard from
  the sender. `confirmed` is 1 when the available leader heard, within the
  minimum election timeout, from servers that with itself are a majority of
  its own membership. What a node heard is forgotten on a new term and on a
  crash.
- **`unconfirmed_ticks`,** ticks without a confirmed leader after the first,
  only in plans that name `series confirmed`; every other timeline table keeps
  its columns.
- **The window** comes from `RaftCluster.config()`; the trace-based
  `Timeline.of` overloads take it as an argument.
- **The series changes nothing in Raft, the network, the trace, or the
  laboratory,** so no earlier fixture or committed dataset changed with it.
- **Evidence (EXP-0029, 2000 runs):**
  - up to 100‰ `confirmed` equalled `available` in at least 99 of 100 runs per
    configuration;
  - with PreVote alone no run lost `available` at any loss level, but at 300‰
    85 of 100 runs had unconfirmed ticks (mean 9.96);
  - PreVote still cut unconfirmed ticks to 0.08 and 0.17 times the plain
    configuration's at 200 and 300‰, and CheckQuorum narrowed the gap between
    the two measures.
- **A correction found while planning v1.16** (ADR-0018, corrected): a
  server refusing an `AppendEntries` of an earlier term no longer echoes its
  probe round. Rounds restart after a crash, so that echo, sent in the
  refuser's newer term, could have confirmed a read or extended a lease of
  the same server leading again. It needs a message delayed past a recovery
  and an election; two golden traces changed in print only, and no committed
  dataset changed.
- **Not yet:** the same measure with client load, where a confirmed leader
  may still fail to commit (since v1.20 the `committing` series measures it
  under a load a plan supplies; EXP-0035).

Design: [ADR-0025](../05-decisions/0025-confirmed-leader-under-loss.md).

## What v1.13 does

- **Each node reads its own clock** (ADR-0024). A clock runs at a rate in
  parts per thousand of true time, 1000 unless a clock fault changes it.
  `NodeContext.now()` returns the node's reading, and timers count the node's
  own ticks. The trace keeps true time.
- **A clock fault:** `scheduleClockRate(at, node, rate)`, from 1 to 4000 per
  thousand, traced as `CLOCK nX rate=R`. Pending timers keep the reading they
  are due at. A crash and a recovery keep the rate.
- **Lease reads** (Ongaro 2014, §6.4.1, Figure 6.3). With `lease=B` (the
  assumed drift bound, at least 1000; it needs the vote lease or PreVote),
  every broadcast of a leader starts a round at its own reading. Once a
  majority echoes a round, the leader holds a lease for the minimum election
  timeout times 1000 divided by the bound, from the round's start.
- **`reads=lease`:** a leader under its lease answers at once (`lease=true`);
  otherwise it serves the query by ReadIndex. A transfer gives the lease up
  for the rest of the term; stepping down, becoming leader, and recovering
  clear it.
- **The log's time never runs backwards:** a leader stamps an entry with the
  later of its reading and the previous entry's time; a snapshot keeps its
  last entry's time.
- **Checked:** a stale lease read is a violation, like a stale ReadIndex read.
- **A correction found while planning v1.18** (ADR-0024, corrected): with a
  lease bound, every server refuses a `RequestVote` while it hears from a
  leader, whatever the vote rule, and a server that recovers waits a minimum
  election timeout before it grants a vote or a pre-vote. Each closes a
  schedule the plan audit found with exact clocks that gave a stale lease
  read: under PreVote alone, and with a follower that crashed and recovered
  while the lease held. No packaged fixture changed.
- **The demo:** `drift lease|read-index RATE`: at t=80 the leader is cut off
  with the reader and its clock runs at RATE; the cut heals at t=200. At 1000
  the lease ends at t=93, before the new leader acknowledges `x=2`; at 100 it
  lasts until t=210, and eight reads are stale.
- **Measurement:** `metrics lease` adds reads answered under a lease and
  `LEASE` queries served by ReadIndex.
- **The laboratory:** `lease=B` on the command line and in the script header,
  a `clock NODE RATE` script line, a rate field and Set clock button in the
  inspector, and the inspector's clock and lease rows.
- **Evidence (EXP-0028, 3000 runs):**
  - ReadIndex never stale (1500 runs);
  - lease reads never stale with the cut-off leader's clock at 1000, 950, or
    500 per thousand;
  - at 250 at most one stale read per run, in 29, 12, and 4 of 100 runs
    (jitter 0, jitter 1, loss); at 100 in 97, 95, and 52, up to eight a run;
  - lease runs sent fewer messages in all 1500 pairs, and without loss
    answered more reads in fewer ticks each in all 1000.
- **Earlier output:** with every clock exact, readings are true time, so every
  earlier fixture and committed dataset is unchanged; a snapshot prints its
  time only when above 0.
- **Not yet:** a fast follower's clock, seeded drift on every clock, and a
  lease counted from the first reply.

Design: [ADR-0024](../05-decisions/0024-lease-reads.md).

## What v1.12 does

- **Sessions expire** (Ongaro 2014, §6.3). A client registers with
  `RegisterClient`; the leader appends a `register` entry, and applying it
  opens a session numbered by the entry's index. The client's requests carry
  that number. A request without one runs in the implicit session of v1.5,
  which never expires.
- **Time comes from the log.** With `RaftConfig.sessionTimeout` above 0, the
  leader stamps each entry with its tick. Just before applying an entry, every
  server expires the registered sessions idle for longer than the timeout by
  that entry's time, so all servers expire the same sessions at the same index.
- **An expired session refuses.** A request in a session that is not open for
  its client does not run; the leader answers it as expired.
- **The client's `SessionPolicy`:** a keep-alive every interval while nothing
  is outstanding (not retried; retried as an option since v1.19), and after an
  expiry either stop (abandon what is waiting) or register again and resend.
- **Snapshots keep registered sessions** with their numbers, floor, and last
  activity.
- **Checked:** a request runs only in a session open for its own client; an
  expired answer is never given in an open or implicit session; a server
  expires only open sessions, just before its next index; every server
  expires the same sessions at each index.
- **A correction found while planning v1.19** (ADR-0022 and ADR-0023,
  corrected): a keep-alive's number holds the floor that a client with a
  window above 1 sends with its writes, until a success answers it or the
  server it went to refuses it. Before, a write could overtake a keep-alive
  under jitter, its floor made the session forget the keep-alive's number,
  and every server ignored the keep-alive as a duplicate it had never
  executed: a monitor violation, reachable only in the laboratory with
  `expiry=T` and `window=W`. No packaged fixture or committed dataset
  changed.
- **The demo:** `sessions stop|reregister`: a steady client, a client cut off
  for 100 ticks at fixed ticks whatever it has done by then, and four
  visitors, with a timeout of 60 (`expiry=T` changes it).
- **Measurement:** `metrics expiry` adds registrations, sessions expired,
  expired answers, and sessions still open. Cluster lines take `expiry=T`.
- **The laboratory:** `expiry=T` on the command line and in the script
  header; lab clients register, keep alive every half timeout, and stop on an
  expiry. The inspector shows a client's session.
- **Evidence (EXP-0027, 1800 runs):**
  - no violation; without a timeout every session stayed open (six, more
    under loss), at 150 two, at 60 one or two;
  - the cut-off client lost `y=1` and `z=1` when it stopped; registering again
    ran a command twice in 100, 41, and 48 of 100 runs at jitter 0, jitter 1,
    and with loss;
  - a client keeping alive every 20 ticks lost its session in 19 of 100 lossy
    runs at 60, and never at 150 or without loss;
  - H0 was not supported in its second half: 2 of 900 `stop` runs ran a
    visitor's write twice, because visitors register again in both variants.
- **Earlier output:** without registration or a timeout, entries carry no time
  and every value prints as before, so every earlier fixture and committed
  dataset is unchanged.
- **Not yet:** clocks that drift (since v1.13), a bound on the number of sessions,
  deduplicated registrations, and retried keep-alives.

Design: [ADR-0023](../05-decisions/0023-session-expiry.md).

## What v1.11 does

- **A client keeps several operations in flight** (Ongaro 2014, §6.3). A
  `ClientPolicy` gives its window: up to that many operations outstanding,
  each in a slot with its own retry timer. With a window above 1, each write
  carries the client's acknowledged floor: the lowest of its writes still
  without a success.
- **Sessions keep a floor.** A server's session for a client is the floor and
  the numbers executed at or above it. A number below the floor counts as
  executed, so the session forgets it. Snapshots keep the floors.
- **No FIFO client order:** writes in flight may execute in another order than
  their client issued them. Raft does not promise it (§11.1.2), so it is
  measured, not prevented. Since v1.17 a client may ask for it (`fifo=on`,
  ADR-0028).
- **Follower reads** (§6.4). With `reads=follower` a client sends each read
  first to its home server. A follower that knows a leader asks it for a read
  index, one request at a time, and batches the queries that arrive meanwhile.
  The leader confirms its leadership as for its own ReadIndex queries. The
  follower answers once it has applied that index. A `readindex` timer gives
  up an unanswered request.
- **Checked:** the monitor requires a follower read, like a ReadIndex read, to
  be never stale. It treats two copies of a request with different floors as
  one request.
- **The demos:** `pipeline WINDOW` (a client writing `x=1` to `x=16` with that
  window) and `readers read-index|follower` (a writer and three readers with
  windows of 4, at the leader or at followers).
- **Measurement:** `metrics sessions` adds when the last operation completed,
  the writes executed out of order, and the largest session. `metrics load`
  adds the busiest server's messages.
- **The laboratory:** `clients=N reads=MODE window=W` on the command line and
  in the script header puts clients after the servers. The command action
  hands a client an operation (`?x` reads). The window draws clients as
  squares, and the inspector lists their operations.
- **Evidence (EXP-0026, 1800 runs):**
  - no violation, duplicate, or stale read;
  - eight writes in flight finished 2.9 times sooner than one at jitter 0;
  - with jitter, every run with four or more in flight reordered some writes;
  - a follower read took about 1.7 times as long, and the busiest server
    handled 42% fewer messages at jitter 0 (28% at jitter 1).
- **Earlier output:** a client with a window of 1 prints and behaves exactly
  as before, so every earlier fixture and committed dataset is unchanged.
- **Not yet:** FIFO client order (since v1.17), session expiry (since v1.12),
  and lease-based reads (since v1.13).

Design: [ADR-0022](../05-decisions/0022-client-features.md).

## What v1.10 does

- **Servers can be added and removed, one at a time** (Ongaro 2014, chapter 4).
  A scenario hands the leader `AddServer(node)` or `RemoveServer(node)`. The new
  membership travels as a configuration entry in the log, and each server uses
  the latest one in its log as soon as it has it, committed or not.
- **Majorities count members only.** Votes, commitment, CheckQuorum, and
  ReadIndex confirmations count the members of the server's latest membership,
  and the server itself only if it is one.
- **A new server is caught up first,** as a learner that does not vote, in
  rounds. A round must end within the minimum election timeout. After ten slow
  rounds, or a timeout without progress, the leader aborts.
- **The leader waits for an entry of its own term to commit** before appending
  the configuration entry. That is Ongaro's 2015 correction to single-server
  changes.
- **A leader that removes itself** stops counting itself, and steps down once
  the change commits.
- **A removed server keeps running.** It stands until it knows its removal
  committed. The opt-in vote lease (`leasevote=on`, §4.2.3) makes servers that
  hear from a leader refuse its vote requests; a transfer's election carries a
  flag the lease lets through.
- **Spares:** `RaftCluster.withSpares` builds servers outside the initial
  membership, with an empty one; they never stand until added.
- **Snapshots keep the membership** of a compacted configuration entry.
- **Checked:** the monitor counts a leader's votes over its own membership. It
  requires a configuration entry to be one server from the last, and appended
  only after the previous one and an entry of the term were applied. It counts
  final logs over the latest committed membership.
- **The `membership` demo:** `add` (a spare n5), `remove` (the member after the
  leader, left running), and `remove-leader`. The catalog has every demo in
  eight configurations: neither, PreVote, CheckQuorum, both, and each of these
  with the vote lease.
- **Measurement:** `metrics membership` adds four columns (changes started,
  committed, aborted, and the ticks to commit); the timeline counts a leader
  available when its side holds a majority of its own membership.
- **Evidence (EXP-0025, 3200 runs):**
  - no violation;
  - without protection a removed server deposed 4–7 leaders per loss-free run;
  - the vote lease kept one leader in every loss-free run, and PreVote also
    kept every term;
  - with a minimum election timeout of 20, additions committed in exactly
    4×latency ticks up to latency 9, and never at 10 or 12;
  - snapshots changed when an addition committed, not whether.
- **Earlier output:** the transfer flag now prints in a transfer's election, so
  the `handover-transfer` golden master changed on those lines. Every other
  fixture and every committed dataset is unchanged.
- **Not yet:** membership controls in the laboratory (since v1.15). Joint
  consensus and catching a server up before the change starts arrived in
  v1.21; durable learners and laboratory controls for either input have not.

Design: [ADR-0021](../05-decisions/0021-membership-changes.md).

## What v1.9 does

- **A server can compact its log** (Ongaro 2014, chapter 5). With
  `snapshot=N`, once a server has applied N entries since its last snapshot, it
  replaces them with a durable `Snapshot`: the key-value state (the last value
  of each key), the client sessions, and how many commands ran. Each server
  does this on its own, leader or follower. 0, the default, never compacts.
- **Indexes stay absolute.** The log keeps the entries after the snapshot, and
  the snapshot's index and term anchor the consistency check.
- **A peer that needs compacted entries gets the snapshot:** the leader sends
  `InstallSnapshot` instead of `AppendEntries`. The follower keeps a matching
  suffix or discards its log, loads the state, and answers like an
  `AppendEntries` at the snapshot's index.
- **A recovered server starts from its snapshot** and applies only the later
  entries.
- **Checked:** the monitor requires a snapshot to be taken only at the applied
  index, with the term of the entry applied there. It continues apply order and
  exactly-once from a snapshot's index, and compares final logs only where both
  keep entries.
- **The `catch-up` demo:** a server is down for 240 ticks while a writer
  cycles over four keys. Without snapshots the leader resends every missed
  entry; with them, one snapshot replaces most of them.
- **Measurement:** `metrics snapshots` adds five columns (snapshots taken,
  sent, installed, entries sent, longest log); a `cluster` line may end with
  `snapshot=N`.
- **The laboratory:** a `snapshot=N` header field and command-line option; the
  inspector and canvas show the snapshot and absolute indexes.
- **Evidence (EXP-0024, 1500 runs):**
  - no violation;
  - without loss every run converged with every log under the threshold;
  - compaction cut the entries the leader carried to 29–57%, mostly entries
    sent to the crashed server;
  - a threshold the run never reached before the recovery changed nothing on
    the wire;
  - at jitter 1 a follower one reply behind was sometimes sent a snapshot.
- Every earlier trace and dataset is unchanged.

Design: [ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md).

## What v1.8 does

- **A leader can hand over before it goes down** (Ongaro 2014, §3.10). A
  scenario, or the laboratory, hands a leader `TransferLeadership(target)`.
  - The leader stops accepting client operations, refusing them with the
    target as hint, and catches the target up by normal replication.
  - Once the target stores its whole log, the leader sends it one
    `TimeoutNow`. The target starts a real election at once, skipping PreVote,
    whose pre-votes the others would refuse while the old leader's heartbeats
    still arrive.
  - If nothing ends the transfer within the minimum election timeout, the
    leader aborts and accepts client operations again.
- **Checked:** the monitor requires a transferring leader to append nothing,
  and only a leader of the term to start a transfer. `Transfers` decides each
  transfer from the trace: completed, aborted, or failed.
- **The `handover` demo:** a leader faces maintenance while a writer writes
  every 10 ticks. `transfer` hands over first; `crash` crashes it at once;
  `lost-target` hands over to a server that has just crashed, and aborts.
- **Measurement:** `metrics transfers` adds four optional columns; plans keep
  the set of optional groups they measure.
- **The laboratory:** a `transfer NODE TARGET` script line and a **Transfer
  here** button.
- **Evidence (EXP-0023):**
  - every loss-free transfer completed (800 runs), in 6–13 ticks;
  - a transfer was unavailable for 4–6 ticks, against a crash's 19–95, in
    every one of 800 pairs;
  - every loss-free lost target aborted;
  - at 100‰, 13–15 of 100 transfers per arm did not complete, mostly because
    the one `TimeoutNow` was lost;
  - a lost target cost about 10 ticks more than a crash, since three survivors
    must all vote alike.
- Every earlier trace and dataset is unchanged.

Design: [ADR-0019](../05-decisions/0019-leadership-transfer.md).

## What v1.7 does

- **Clients read as well as write.** An operation `?x` reads key `x`; the state
  machine's commands `x=v` are read as a key-value store. A scenario can hand a
  client further operations as input, so a writer and a reader can act at
  chosen ticks.
- **Two read modes** per client: `LOCAL` (a leader answers at once from its own
  state machine) and `READ_INDEX` (Ongaro 2014, §6.4: after a commit in its own
  term, the leader confirms by a heartbeat round, echoed by a majority, that
  nobody has replaced it). `AppendEntries` and `AppendReply` carry the round's
  `probe` number, printed only when it is set.
- **Linearizability checked:** `Reads` judges every answered read against the
  writes acknowledged before it began. The monitor requires each read's value to
  match the log, and a `READ_INDEX` read never to be stale.
- **The `stale-read` demo:** a reader is cut off with the old leader while the
  writer writes `x=2` on the other side. `LOCAL` answers `x=1`, a stale read;
  `READ_INDEX` waits for the heal and answers `x=2`.
- **Measurement:** `metrics reads` adds three optional columns.
- **Evidence (EXP-0022):** no stale `READ_INDEX` read in 480 runs; `LOCAL`
  without CheckQuorum stale in 119 of 120 runs without loss; with CheckQuorum
  none, by a timing margin as small as one tick. ReadIndex cost about 150 read
  ticks more, nearly all of it waiting for the heal.
- Every earlier trace and dataset is unchanged.

Design: [ADR-0018](../05-decisions/0018-read-only-queries.md).

## What v1.6 does

- **A cluster line may name a latency:**
  `cluster nodes=N timeout=MIN-MAX heartbeat=H latency=L`. Either every line in
  a plan names one or none does. The demos then build their mesh with that
  latency instead of 2 ticks, and a lab script takes it instead of its header's.
- **A `latency` column** after `heartbeat`, in all four tables, only in plans
  whose cluster lines name a latency; chart files are tagged `-lat2` and so on.
  Every committed dataset regenerates unchanged.
- **A limit found on the way:** the `client` demo's crash rule needs at least
  two ticks of latency. With one, the acknowledgements arrive at the crash tick
  and are delivered first, so the leader answers before it crashes. A test pins
  this.
- **Evidence (EXP-0021):** doubling every length (timeouts, heartbeat, latency,
  and the run) changed no mean beyond its pre-registered tolerance; doubling the
  latency alone delayed the first leader and lengthened unavailability without
  changing CheckQuorum's step-downs; a 40-tick window at heartbeat 8 behaved
  like EXP-0019's heartbeat 4. In this model the ratios set the result, not the
  tick unit.

Design: [ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md).

## What v1.5 does

- **A client on the network:** `RaftClient` runs on its own node, sends one
  request at a time (`ClientRequest(sequence, command)`), and retries on a
  refusal (to the hint, or the next server) or after its timeout (20 ticks in
  the demo). Its requests and the answers can be lost like any message.
- **Servers:** a leader appends the request with its `RequestId`; a non-leader
  answers with its hint. Only the leader that appended an entry answers its
  client, when it applies it.
- **Sessions:** the state machine keeps, per client, the sequence numbers it
  executed, and applies a repeat without executing it (`duplicate=true`). The
  sessions are rebuilt by applying the log after a recovery. A new monitor rule
  checks that a request runs at most once per incarnation.
- **Three client modes** and the **`client` demo**: a leader commits the third
  command and crashes before answering. At-least-once runs it twice;
  exactly-once ignores the copy; at-most-once abandons a command that ran.
- **Measurement:** `metrics clients` adds five optional columns.
- **Evidence (EXP-0020):** exactly-once had no duplicate in 240 runs;
  at-least-once ran 149 commands again; both sent identical traffic. Two
  predictions failed under loss, because the scenario's crash did not always
  happen.
- Every earlier trace and dataset is unchanged.

Design: [ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md).

## What v1.4 does

- **Plans may name clusters:** `cluster nodes=N timeout=MIN-MAX heartbeat=H`.
  Every scenario then runs on every listed cluster (scenarios, then clusters,
  then conditions, then seeds). PreVote and CheckQuorum stay the scenario's
  own; latency stays 2 ticks for the demos and the script's own for scripts
  (v1.6 lets a cluster line set it).
- **Demos on other sizes.** `raft`, `replicate`, and `stale-leader` need at least
  3 nodes; the partition demos keep a two-node side and need 5. A lab script
  needs as many nodes as the highest it names. The runner checks every pair
  before the first run.
- **Tables:** four identity columns (`nodes`, `timeout_min`, `timeout_max`,
  `heartbeat`) only in plans with `cluster` lines. Every committed dataset is
  unchanged. Charts are drawn once per cluster.
- **A timeline summary** (`NAME-timeline-summary.csv`) for plans with `series`
  lines: the time metrics' means per group. It reproduces the means EXP-0017 and
  EXP-0018 computed outside the tool.
- **Evidence (EXP-0019):**
  - PreVote's and CheckQuorum's earlier results hold for heartbeat 8 and depend
    strongly on the heartbeat. At heartbeat 12, PreVote alone lost a leader in
    4 of 30 runs at 300‰; with PreVote, CheckQuorum cost 0.00, 22.83, and 96.47
    ticks without an available leader at heartbeat 4, 8, and 12;
  - seven nodes lose more leaders without options; three nodes pay more for
    CheckQuorum (narrowly).

Design: [ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md).

## What v1.3 does

- **A timeline per run** (`Timeline`), replayed from the typed trace, with four
  series at the end of every tick:
  - `available`: a leader that could commit now;
  - `leaders`: nodes that believe they lead;
  - `term`: the highest term so far;
  - `applied_spread`: how far apart up nodes' applied entries are.
- **Three time metrics per run:**
  - `unavailable_ticks`: ticks without an available leader, after the first one;
  - `stale_ticks`: ticks in which a node believes it leads but could not
    commit;
  - `settled_tick`: from when the final leader stays available.
- **Plans opt in** with `series` lines. `report` then also writes a timeline
  table, a series table sampled every 10 ticks, and line charts (Okabe–Ito
  colors, one dash pattern per line). `timeline PLAN` prints the timeline
  table. Plans without `series` lines and every committed dataset are
  unchanged.
- **Evidence:**
  - a stale leader lasts 90–99 ticks without CheckQuorum and about 30 with it
    (EXP-0017);
  - with PreVote, an available leader at every tick after the first, at every
    loss level (EXP-0018);
  - EXP-0011's non-converged runs were settling, as its manual replays found.

Design: [ADR-0014](../05-decisions/0014-time-series-metrics.md).

## What v1.2 does

- **CheckQuorum, opt-in** (`RaftConfig.checkQuorum`, `checkquorum=on`, or
  `checkquorum=on` in a lab script's header). Every `electionTimeoutMin` ticks,
  a leader checks whether a majority, counting itself, sent an AppendEntries
  reply of its term since the last check.
  - With a majority, it checks again after another window.
  - Without one, it steps down in the same term with the same vote. From then
    on its clients are refused ("no leader") instead of losing commands.
- **`stale-leader` demo:** the leader is cut off alone while its client keeps
  sending commands. Each command is reported as applied, rejected, or lost.
- **Evidence:**
  - a cut-off leader lost 1 to 3 commands instead of 8 (EXP-0015);
  - without PreVote, CheckQuorum makes the cut-off node depose the other side's
    leader at the heal. With PreVote it does not, except in one pair, which is
    reported as such;
  - no step-down at 0–100‰ loss. With PreVote, 12 of 30 runs at 300‰ had a
    working leader give way (EXP-0016).
- With CheckQuorum off, every earlier trace and dataset is unchanged.

Design: [ADR-0013](../05-decisions/0013-checkquorum.md).

## What v1.1 does

- **PreVote, opt-in** (`RaftConfig.preVote`, `prevote=on`, or `prevote=on` in a
  lab script's header). A node whose election timer fires becomes a
  **pre-candidate** in its own term. It keeps its vote and asks whether a
  majority would vote for it in the next term, and only a majority of grants
  starts the real election.
- **The voter's rule:** grant only for a higher proposed term and an up-to-date
  log, and only if no leader was heard within the minimum election timeout.
  Answering changes nothing at the voter.
- **Evidence:**
  - with PreVote, the disruptive rejoin of EXP-0002 is gone (40/40 runs) and no
    leader is deposed by message loss (EXP-0014);
  - the cost: one extra round trip before every election (+4 ticks), and more
    split elections on a three-node side (EXP-0013).
- With PreVote off, every earlier trace and dataset is unchanged.

Design: [ADR-0012](../05-decisions/0012-prevote.md).

## What v1.0 does

- **Plans as data.** A `chronos-experiment/1` file lists scenarios, network
  conditions, seeds, and the metrics to chart. Every combination is one run on
  a fresh cluster. A scenario is a demo or `script:PATH`, a lab script that
  takes each run's seed and conditions.
- **Metrics from typed facts.** Fourteen whole-number metrics (events, messages,
  first leader tick, leader terms, final term, commands, rejected, accepted,
  applied, accepted but never applied, converged, violations) are computed from
  the trace's typed events and the final cluster. A missing value stays empty.
- **Results bound to code.** `experiment PLAN` prints one CSV row per run.
  `report PLAN DIR` writes that table and a summary (n, mean, minimum, maximum
  per group). Each starts with a provenance line: experiment, run count, commit,
  SHA-256 of the sources, and Java version. It also writes one bar chart per
  `chart` line.
- **Committed evidence.** The EXP-0002 and EXP-0011 datasets are in
  `docs/06-experiments/data/`. EXP-0011's hypotheses were committed before its
  run.
- **Presentation drafts** in `docs/10-presentation/`. Every figure comes from a
  command.

Design: [ADR-0011](../05-decisions/0011-experiment-runner.md).

## What v0.5 does

- **One window** (`java -jar build/chronos.jar lab`):
  - nodes colored by status, messages moving along the links, and the
    partition cut drawn in red;
  - an inspector with the selected node's log;
  - the event log and the current script;
  - Step, +10, Play/Pause (one tick per timer firing), Rewind 10, Reset, Crash,
    Recover, Partition (selected nodes from the rest), Heal, Send to leader,
    and Send to selected.
- **Every control applies at the current tick and is recorded.** The script
  (setup, controls with ticks, end tick) replays headlessly to the identical
  trace (`script FILE`) or picture (`render FILE PNG`). Rewind re-executes the
  run up to an earlier tick.
- **Separation:** the window sees only immutable views and a controller, never
  Raft or network objects. Everything runs on the Event Dispatch Thread, and
  `check-architecture` enforces the boundary.

Design: [ADR-0010](../05-decisions/0010-swing-laboratory.md).

## What v0.4 does

- **Replication.**
  - Client commands reach a node as scenario input. A leader appends each one
    and replicates it with AppendEntries, at most 16 entries per message.
  - A follower accepts entries only after the consistency check on
    `prevLogIndex`/`prevLogTerm`. It truncates only a conflicting suffix, so a
    late or duplicated message never erases anything.
  - The leader backs off `nextIndex` one entry at a time, never below what the
    follower already matches.
- **Commitment.**
  - The leader commits the highest entry **of its current term** stored on a
    majority.
  - A new leader appends a `noop` entry, so entries from earlier terms commit
    through it.
  - Committed entries are applied in index order and observed as `EntryApplied`.
- **Faults.**
  - Recovery keeps term, vote, and log, and resets everything else; the state
    machine is rebuilt from index 1.
  - Partitions drop messages at delivery time.
  - Non-leaders reject commands visibly (`CommandRejected` with a leader hint).
- **Monitoring.** In addition to the v0.3 election checks, `RaftInvariants` checks:
  - state-machine safety (one entry per index, across nodes and incarnations);
  - apply order (1, 2, 3, … per incarnation);
  - log matching and leader completeness on the final logs.

Design: [ADR-0009](../05-decisions/0009-replication-recovery-partitions.md).

## Not claimed

- The laboratory has been run on a virtual display (Xvfb) only, not yet on a
  physical desktop. Since v1.26 it has a graphical time axis (ADR-0037): each
  server's status and term at the end of every tick, the partitions, the
  actions, and marks for a closed list of notes, read from the trace. It shows
  the run that was executed, not runs that could have been; marks say what was
  noted, not why; a client's lane shows only marks; one pixel column shows one
  status (zoom in to see every tick); messages, commit indexes, and
  configurations are not drawn. A click back re-executes from tick 0, so its
  cost grows with the tick clicked, and the event budget of one advance can
  refuse a very long one; the recording ahead lives in the window only and is
  not saved. That the axis agrees with the view at every tick is EXP-0041's
  hypothesis, not yet run on held-out seeds.
- PreVote and CheckQuorum are opt-in and off by default, so the demos still show
  the disruptive rejoin and the stale leader unless switched on.
- CheckQuorum bounds a cut-off leader's losses but does not end them: commands
  it accepts in its first 20 to 30 ticks are still lost.
- The vote lease on real votes (§4.2.3) is opt-in and off by default too.
- An automatic transfer's target is chosen from the log and recent replies
  only: a server that fails within an election timeout of the request can be
  chosen, and the transfer then aborts; in a leadership's first round trip
  the choice is by position alone.
- Joint changes and catch-ups ahead are inputs only, with no laboratory
  control; a catch-up ahead lives as long as its leader's leadership; a joint
  change cannot be abandoned once C_old,new is appended; and the laboratory's
  controls hand a change to the server leading at that tick and record it, so
  a script replayed on another seed applies it only where that server leads
  (EXP-0030).
- Follower reads ask the leader for a read index, so on servers in regions
  (ADR-0035) they are never faster than the same reads at a stable leader: with
  two latency levels the trip from the reader to the leader is never longer
  than the trip through the reader's server. Serializable reads, answered by
  the reader's home from its own state, are faster and may be stale; they are
  neither linearizable nor monotonic (a client that retries at another server
  may see an older state), unless the client tracks what it has seen (v1.25). Latency has two levels, symmetric and fixed for the
  run; timing is stated, not enforced (a far leader's round can reach the
  follower's give-up time or a lease's length, and a cluster split evenly
  across two regions needs a far vote for every election). The leader runs one
  probe round per read-index request or query, unless `batchreads=on`, which
  keeps one round outstanding (ADR-0027).
- Lease reads are opt-in and safe only while no clock drifts beyond the bound;
  the demo breaks the bound on purpose with one slow leader at a fixed tick.
  Every server's clock may drift (a rate drawn once per run); clients' clocks
  stay exact; rates do not wander; a lease counts from its round's start.
- A client's writes in flight have no FIFO order unless the client asks for
  it (`fifo=on`), which holds a write until the one before it reaches the
  leader's log. Even then reads are not ordered with writes (unless the client
  tracks what it has seen, v1.25), a lost write
  holds the writes behind it until it is retried, and across a session expiry
  a write that ran in the old session may run again after later ones. The
  pipeline demo changes leader only under loss; FIFO order across crashes,
  partitions, and expiry is checked by property tests, not measured.
- Sessions expire only by the log's time, stamped by leaders whose clocks may
  drift since v1.13; the stamps never run backwards. Time moves only when entries are appended,
  so an idle cluster expires nothing. Keep-alives are retried and
  registrations keep their number only with `retried=on`; a registration can
  open a second session once its first is gone, and a late copy can open one
  its client never uses; the optional bound evicts by recency, can evict a
  live client, and gives no progress guarantee to clients that register
  again; implicit sessions are unbounded; drift ages sessions at the leader's
  rate.
- Message sizes are records, not bytes, and a header costs nothing. The
  bandwidth is one rate for every link, rounded down per message (two
  one-record messages cost nothing where one two-record message costs a tick),
  and links do not queue, so a large message never delays a heartbeat sent
  after it; messages without records never wait. The only gap a bandwidth opens
  is before the first large message to a live follower (with CheckQuorum, the
  leader's side of that gap too). One chunk is in flight per peer, a partial
  snapshot is lost in a crash, a new leader restarts a transfer from record 0,
  and a transfer can lose the race against compaction (a small threshold, a
  large state, a low bandwidth). The anchor uses only the leader's view and
  costs a refusal when it is wrong. A member receiving chunks counts as heard
  from for an automatic transfer. The final-state check compares end states
  only (ADR-0034's limits).
- Reads that follow what a client has seen (`seen=on`, v1.25) are a guarantee
  per client and only for what that client heard: a tracking client's read can
  still miss another client's acknowledged write, and a write of its own still
  in flight (with FIFO order it follows every write issued before an
  acknowledged one). There is no causal order across clients (no client hands
  another what it has seen), and nothing survives a client crash, since
  clients do not recover. The guarantee is about indexes, not values: an
  earlier write of the same client that runs again later (an at-least-once
  retry, or a write re-run after a session expiry) can overwrite a later one,
  and a tracked read then shows the earlier value, correctly by the rule. A read
  below what its client has seen waits at the server with no server timer, one
  entry per attempt, until the server applies that far or crashes; at a server
  that never will (a spare, a removed server, one cut off for good) it stays for
  the whole run, and the client's own timeout sends the read on. The inspector
  does not show a client's index.
- Without `disk=`, durable writes are modeled as instantaneous and atomic.
  With a disk (v1.27, ADR-0038) a sync takes the same time whatever it
  carries and covers every write made before it completes; a crash and a sync
  due at one tick run in the order they were scheduled; torn writes tear
  between records, never inside one, and keep a prefix in the order written
  (no reordering disk); only crashes lose writes, a server that loses data it
  had synced is modeled only as answering early, within one delay, and no
  server knows it lost anything or recovers specially (no new identity, no
  abstaining from votes, no recovery from replicas); corruption and latent
  sector errors are not modeled. Persisting first holds every message,
  heartbeats included, so a disk delay near the election timeout costs
  elections (at `disk=8` the demos' timing breaks §3.9's requirement on
  purpose); timing is stated, not enforced. After the first lost write the
  timeline leaves election safety to the monitor for the rest of the run.
  Answering early, the monitor sees a vote granted twice only through what
  follows from it. A halted server stays up and ignores everything; the
  laboratory shows it as the follower it last noted. While a server is down,
  the report and the laboratory show its log in memory, writes its recovery
  will drop included. Whether the rule keeps every run safe when the power
  fails, and what it costs, is EXP-0042's question, not yet run on held-out
  seeds.
- Run files (v1.28, ADR-0039) replay a run on the build that wrote it; on
  another build a match or a mismatch is reported, not promised. They cover
  runs of a `RaftCluster` built without given logs (not `flood`, `ordering`,
  or a network driven alone) that did not stop early. The file's SHA-256 is not
  a signature: a resealed edit is refused only where it breaks the written form
  or changes the replay. A replay compares the trace (every line, through its
  SHA-256) and the file's end, events, and draws, not the nodes' state beyond
  what the trace shows; notes are compared as text. The network keeps the whole
  trace in memory while a run lasts, so a very long run is bounded by memory;
  a full file is about 100 bytes a trace line (about 53 MB for 100 000 ticks at
  the development rate), a digest file about a kilobyte. The laboratory opens
  only its own runs. Every run behind every committed dataset replayed from its
  file on the build that wrote it (EXP-0043, 98 730 runs).
- Leader election and convergence are liveness observations under the stated
  timing; finite seeded runs are evidence, not proofs.
- Experiment metrics are in ticks and counts, not performance benchmarks.
  `converged` is a snapshot at the horizon. The v1.3 timelines add per-tick
  series, but `available` sees partitions, not message loss (since v1.14
  `confirmed` sees loss as unheard replies, and since v1.20 `committing` sees
  commands that commit, but only under a load a plan supplies), and the
  series tables sample every 10 ticks.
- Plans vary seeds and network conditions, and since v1.4 cluster lines vary
  the size, the Raft timing, the latency, the snapshot threshold, the
  session timeout, and since v1.19 the bound on open sessions; a line's
  latency applies to every link.
- The presentation materials are drafts. They are not evidence that the student
  understands the code, and the course has not approved them.

Earlier evidence: [verification](verification.md) and experiments
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md) through
[EXP-0010](../06-experiments/EXP-0010-laboratory.md).

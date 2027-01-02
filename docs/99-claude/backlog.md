---
title: "Scoped development backlog"
type: reference
status: accepted
created: 2026-10-17
updated: 2027-01-02
tags: [chronos]
---

# Scoped development backlog

Pure Java is an explicit constraint: do not reintroduce the superseded external
toolchain or a non-JDK UI library. See [ADR-0005](../05-decisions/0005-jdk-only-project.md).
The user has authorized autonomous progress through the [roadmap](../01-project/roadmap.md);
finish and verify each milestone before starting the next.

## Done

- [x] v0.1 audit and Java 25 gate; see the [audit journal](../07-journal/2026-10-20-v0.1-audit.md).
- [x] v0.2 fixed-latency network; see the [v0.2 journal](../07-journal/2026-10-20-v0.2-network.md).
- [x] v0.2.1 seeded jitter and loss; see the [v0.2.1 journal](../07-journal/2026-10-20-v0.2.1-seeded-variability.md).
- [x] v0.3 Raft elections and heartbeats; see the [v0.3 journal](../07-journal/2026-10-20-v0.3-raft-elections.md).
- [x] v0.4 replication, recovery, partitions, client commands, EXP-0002; see the [v0.4 journal](../07-journal/2026-10-20-v0.4-replication.md).
- [x] v0.5 Swing/AWT laboratory with replayable scripts; see the [v0.5 journal](../07-journal/2026-10-20-v0.5-laboratory.md).
- [x] v1.0 experiment runner, committed datasets (EXP-0002 re-run, EXP-0011), bar
  charts, and draft presentation materials; see the [v1.0 journal](../07-journal/2026-10-20-v1.0-experiments.md).
  A line chart was considered in this backlog; the ADR chose bar charts only.
- [x] v1.1 PreVote (the owner's choice, 2026-10-21), opt-in, with EXP-0013 and EXP-0014;
  see the [v1.1 journal](../07-journal/2026-10-21-v1.1-prevote.md).
- [x] v1.2 CheckQuorum (the owner's choice, 2026-10-21), opt-in, with EXP-0015 and EXP-0016;
  see the [v1.2 journal](../07-journal/2026-10-21-v1.2-checkquorum.md).
- [x] v1.3 time-series metrics (the owner's choice, 2026-10-21), with EXP-0017 and EXP-0018;
  see the [v1.3 journal](../07-journal/2026-10-21-v1.3-time-series.md).
- [x] v1.4 cluster size and Raft timing in plans (the owner's choice, 2026-10-21), with
  EXP-0019; see the [v1.4 journal](../07-journal/2026-10-21-v1.4-cluster-shapes.md).
- [x] v1.5 client retries with deduplication (the owner's choice, 2026-10-21), with
  EXP-0020; see the [v1.5 journal](../07-journal/2026-10-21-v1.5-client-retries.md).

## Chosen (2026-10-21: "lets go for both candidates")

- [x] **v1.6 timing beyond the ratio** (from EXP-0019): latency in cluster lines
  (ADR-0015 left it out) and a longer minimum timeout at the same heartbeat, to
  tell the window's length from the heartbeat ratio;
  [ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md), EXP-0021, and the
  [v1.6 journal](../07-journal/2026-10-21-v1.6-latency.md).
- [x] **v1.7 read-only queries with several clients** (from ADR-0016 and
  EXP-0020): linearizable and possibly stale reads, a reader and a writer on
  the network at once; [ADR-0018](../05-decisions/0018-read-only-queries.md),
  EXP-0022, and the [v1.7 journal](../07-journal/2026-10-21-v1.7-read-only-queries.md).

## Chosen (2026-10-21: "lets do 1 through 4 in order")

After v1.7 the session proposed four milestones; the owner chose all four, in
this order. Each still gets its ADR first and is finished and verified before
the next starts.

- [x] **v1.8 leadership transfer** (Ongaro 2014, §3.10): a leader hands over to a
  caught-up follower with `TimeoutNow`, so a planned step-down costs no
  election timeout; it aborts after about an election timeout;
  [ADR-0019](../05-decisions/0019-leadership-transfer.md), EXP-0023, and the
  [v1.8 journal](../07-journal/2026-10-21-v1.8-leadership-transfer.md).
- [x] **v1.9 snapshots and log compaction** (§5): a server compacts its applied
  prefix into a snapshot; a leader sends `InstallSnapshot` to a follower too far
  behind; [ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md),
  EXP-0024, and the
  [v1.9 journal](../07-journal/2026-10-21-v1.9-snapshots.md).
- [x] **v1.10 membership changes** (§4): adding and removing servers, one at a
  time, with catch-up rounds, Ongaro's 2015 rule, the §4.2.3 vote lease (opt-in),
  and the transfer's flag;
  [ADR-0021](../05-decisions/0021-membership-changes.md), EXP-0025, and the
  [v1.10 journal](../07-journal/2026-10-21-v1.10-membership-changes.md).
  Left for later: membership controls in the laboratory (an Add server and a
  Remove server button, and `add NODE` and `remove NODE` script lines).
- [x] **v1.11 client features** (§6.3, §6.4): follower reads (a follower asks
  the leader for a read index), several requests outstanding per client (a set
  of sequence numbers with an acknowledged floor), and clients and reads in the
  laboratory and its scripts;
  [ADR-0022](../05-decisions/0022-client-features.md), EXP-0026, and the
  [v1.11 journal](../07-journal/2026-10-22-v1.11-client-features.md).

## Chosen (2026-10-22: "okay go ahead 1-6 in order")

After v1.11 the owner chose all six candidates below, in this order: v1.12 to
v1.17. Each still gets its ADR first and is finished and verified before the
next starts.

- [x] **v1.12 session expiry** (§6.3, Figure 6.1): registered clients, entries
  stamped with the leader's time, expiry as entries apply, keep-alives, stop or
  register again, and the `sessions` demo with faults at fixed ticks;
  [ADR-0023](../05-decisions/0023-session-expiry.md), EXP-0027, and the
  [v1.12 journal](../07-journal/2026-10-22-v1.12-session-expiry.md).
- [x] **v1.13 lease-based reads with clocks that drift** (§6.4.1, Figure
  6.3): a clock per node with faults that change its
  rate, an opt-in lease bound that needs the vote lease or PreVote, lease reads
  that fall back to ReadIndex, and the `drift` demo;
  [ADR-0024](../05-decisions/0024-lease-reads.md), EXP-0028, and the
  [v1.13 journal](../07-journal/2026-10-23-v1.13-lease-reads.md).
- [x] **v1.14 availability under loss in `available`**: a `confirmed` series
  beside `available`, and `unconfirmed_ticks` where a plan asks for it; the
  probe round echo corrected in passing (ADR-0018);
  [ADR-0025](../05-decisions/0025-confirmed-leader-under-loss.md), EXP-0029,
  and the [v1.14 journal](../07-journal/2026-10-23-v1.14-confirmed-leader.md).
- [x] **v1.15 membership controls in the laboratory:** spares in the setup,
  `add` and `remove` script lines that record the server the change was handed
  to, two controls for the current leader, a members row, and a dashed outline
  for servers outside the membership;
  [ADR-0026](../05-decisions/0026-lab-membership-controls.md), EXP-0030, and
  the [v1.15 journal](../07-journal/2026-10-23-v1.15-lab-membership.md).
- [x] **v1.16 one probe round for many reads:**
  `batchreads=on`, one probe round outstanding at the leader, reads served
  meanwhile waiting for the next round, the read index fixed when a read is
  served, `metrics rounds`, and `-batchreads` names for the readers demos;
  [ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md), EXP-0031,
  and the [v1.16 journal](../07-journal/2026-10-24-v1.16-one-round-for-many-reads.md).
- [x] **v1.17 FIFO client order as an option:**
  `fifo=on` for exactly-once clients, each write naming its outstanding
  predecessor, a leader that holds a write until it has that one and appends
  the held writes behind it, `metrics fifo`, and `pipeline-W-fifo`;
  [ADR-0028](../05-decisions/0028-fifo-client-order.md), EXP-0032, and the
  [v1.17 journal](../07-journal/2026-10-24-v1.17-fifo-client-order.md).

## Candidates (as listed after v1.11; all six chosen)

1. **Session expiry** (§6.3), and client scenarios whose faults do not depend
   on the clients' progress, which would make loss sweeps cleaner (EXP-0020's
   H3 and H4, EXP-0022's H2).
2. **Lease-based reads** (§6.4.1) with clocks that drift, so that the lease's
   assumption can fail; the model would need a clock per node.
3. **Availability under loss in `available`.** It sees partitions, not message
   loss (ADR-0014). A link-level view would need per-link delivery facts in the
   timeline.
4. **Membership controls in the laboratory** (left from v1.10): an Add server
   and a Remove server button, and `add NODE` and `remove NODE` script lines.
5. **One probe round for many reads** (from EXP-0026): the leader runs a probe
   round for each `READ_INDEX` query. Batching the queries that wait, as a
   follower batches its requests, would cut the leader's load; measured before
   and after, like PreVote.
6. **FIFO client order as an option** (§11.1.2, from EXP-0026): a leader that
   appends a client's writes in sequence order, holding back a write whose
   predecessor has not arrived, so that a window keeps its order; measured
   against the reordering EXP-0026 found.

## Chosen (2026-10-24: "okay go ahead with candidates 1-11 in order")

After v1.17 the owner chose all eleven candidates below, in this order: v1.18
to v1.28. Each still gets its ADR first, which sets its scope, and is finished
and verified before the next starts. They were drawn from the open questions,
the status note's "Not claimed" section, and the limits v1.16's and v1.17's
plans record.

- [x] v1.18 **clocks, continued:** seeded drift on every clock, a fast
  follower's clock, and a lease counted from the first reply (EXP-0028).
  Done: [ADR-0029](../05-decisions/0029-clocks-continued.md) (after a
  correction of ADR-0024's voters' rules),
  [EXP-0033](../06-experiments/EXP-0033-clocks-continued.md), the probe and
  the gate in [verification](../01-project/verification.md), and the
  [v1.18 journal](../07-journal/2026-10-24-v1.18-clocks-continued.md).
- [x] v1.19 **sessions, continued:** retried keep-alives, a bound on open
  sessions, and registrations that are not run twice (EXP-0027).
  Done: [ADR-0030](../05-decisions/0030-sessions-continued.md) (after a
  correction of ADR-0022's floor for keep-alives),
  [EXP-0034](../06-experiments/EXP-0034-sessions-continued.md) (12 of 13
  hypotheses supported, RB3 not), the probe and the gate in
  [verification](../01-project/verification.md), and the
  [v1.19 journal](../07-journal/2026-10-24-v1.19-sessions-continued.md). Left open by its ADR:
  retried keep-alives for lab clients, a leader-side check for registration
  copies, and a bound on implicit sessions.
- [x] v1.20 **availability with client load:** the `confirmed` series beside
  commands that actually commit, since a confirmed leader may still fail to
  commit (EXP-0029).
  Done: [ADR-0031](../05-decisions/0031-commands-that-commit.md) (the
  `committing` series with `stalled_ticks` and `longest_stall`, eight writer
  lab scripts),
  [EXP-0035](../06-experiments/EXP-0035-commands-that-commit.md) (H0–H7
  supported), the probe and the gate in
  [verification](../01-project/verification.md), and the
  [v1.20 journal](../07-journal/2026-10-24-v1.20-commands-that-commit.md). Left open by its ADR: a series of writes held
  at the leader, and the client's retry target after a timeout.
- [x] v1.21 **membership, continued:** catching a new server up before its
  change starts, and joint consensus (EXP-0025).
  Done: [ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md)
  (the `CatchUp` and `JointChange` inputs, the monitor's joint rules, the
  `membership add-ahead`, `replace`, and `replace-joint` demos),
  [EXP-0036](../06-experiments/EXP-0036-catch-up-ahead-and-joint-consensus.md)
  (H0–H8 supported, H9 not), the probe and the gate in
  [verification](../01-project/verification.md), and the
  [v1.21 journal](../07-journal/2026-10-24-v1.21-joint-consensus.md). New candidates from its ADR: a
  "Replace" control in the laboratory (a joint change by hand); durable
  learners, kept in the configuration so that a catch-up survives a leader
  change; and learners that serve reads with relaxed consistency (§4.2.1).
- [x] v1.22 **transfers to an automatic target,** the most caught-up follower
  (EXP-0023).
  Done: [ADR-0033](../05-decisions/0033-automatic-transfer-target.md) (the
  `AutoTransfer` input and `AutoTransferRejected`, the monitor's target rule,
  the `handover auto`, `down-target`, and `down-auto` demos, Transfer (auto) in
  the laboratory's inspector and `transfer NODE auto`),
  [EXP-0037](../06-experiments/EXP-0037-automatic-transfer-target.md) (H0–H6
  supported), the probe and the gate in
  [verification](../01-project/verification.md), and the
  [v1.22 journal](../07-journal/2026-10-27-v1.22-automatic-transfer.md). New candidate from its ADR: a
  transfer target by preference (load, place), after per-link latency (v1.24).
- [x] v1.23 **message sizes and chunked snapshots,** and no snapshot for a
  follower one reply behind (EXP-0024).
  Done: [ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md)
  (message sizes in records and an opt-in bandwidth, opt-in chunks with
  `SnapshotReply`, an opt-in `AppendEntries` anchored at the snapshot, the
  monitor's final-state check, `metrics sizes`, `bandwidth=` and `chunk=` in
  cluster lines, `catch-up wide=on`, the options on the command line, in lab
  scripts, and in the walkthrough tool),
  [EXP-0038](../06-experiments/EXP-0038-message-sizes-and-chunked-snapshots.md)
  (HA0–HA5 and HB0–HB7 supported), the probe and the gate in
  [verification](../01-project/verification.md), and the
  [v1.23 journal](../07-journal/2026-10-27-v1.23-message-sizes.md). New candidates from its ADR: links
  that queue (head-of-line blocking, with a leader that backs off an
  unresponsive peer), and a bandwidth per link or per sender after per-link
  latency (v1.24).
- [x] v1.24 **per-link latency,** so that a follower read can be nearer than
  the leader and the follower-read trade-off can turn (EXP-0026, EXP-0031).
  Done: [ADR-0035](../05-decisions/0035-servers-in-regions.md), servers in
  regions (`network.Mesh`, `regions=LETTERS far=TICKS`: one latency within a
  region and another between two, symmetric, no shape), clients placed with a
  server, an opt-in `serializable` read mode answered at once by the client's
  home from its own state, `metrics places`, regions in cluster lines, demos,
  the lab, and scripts, the catalog's `readers-serializable`, tests, fixtures,
  and the [v1.24 journal](../07-journal/2026-10-27-v1.24-regions.md);
  [EXP-0039](../06-experiments/EXP-0039-servers-in-regions.md) (HA0–HA3 and
  HB0–HB10 supported), the probe and the gate in
  [verification](../01-project/verification.md). New candidates from its ADR: asymmetric links,
  latency that changes during a run, a client's own region, placement-aware
  leadership (a transfer target or a first leader by place), monotonic reads
  for serializable clients (v1.25 is the natural place), lease reads at
  followers, and regions drawn in the laboratory (v1.26).
- [x] v1.25 **reads ordered after a client's own writes,** on top of v1.17's
  FIFO order (ADR-0028). Done: [ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md),
  an opt-in client option (`seen=on`) by which a client keeps the highest log
  index any answer gave it and sends it with every request (Ongaro §6.4.1); a
  success names its entry's index; a server holds a serializable read until it
  has applied that index, and a leader serves a local or lease read below it by
  ReadIndex (`QueryHeld`); read-your-writes and monotonic reads per client, and
  with FIFO order the writes issued before an acknowledged one; a monitor rule,
  `metrics seen`, the `read-back` demo and its six catalog names, the lab's
  `seen=on`, tests, fixtures, and the
  [v1.25 journal](../07-journal/2026-11-03-v1.25-read-back.md);
  [EXP-0040](../06-experiments/EXP-0040-reads-that-follow-what-a-client-has-seen.md)
  (H0–H8 supported), the probe and the gate in
  [verification](../01-project/verification.md). New candidates from its ADR: causal order across clients (a
  client handing another what it has seen, ZooKeeper's `sync()` case), reads
  ordered after a client's writes still in flight, a server that redirects or
  refuses a read it cannot serve yet instead of holding it, and a client's index
  in the laboratory's inspector (v1.26).
- [x] v1.26 **a graphical time axis in the laboratory** beside the event log
  and rewind. Done: [ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md),
  a headless `TimeAxis` read from a lab run's trace and actions (spans of one
  status and term per server, cuts, actions, marks for a closed list of notes),
  drawn under the cluster canvas with a readout and zoom; a click moves the run
  to a tick, back by re-execution as ADR-0010's rewind while keeping the run
  left as a recording ahead, forward along it (`LabSession.follow`); clicks are
  never recorded; `axis FILE` and `axis-check PLAN [DIR]`, tests, five
  fixtures, the walkthrough's clicks, and the
  [v1.26 journal](../07-journal/2026-11-04-v1.26-time-axis.md);
  [EXP-0041](../06-experiments/EXP-0041-time-axis.md) (H0–H3 supported), the
  probe and the gate in [verification](../01-project/verification.md). **Left for later, unscheduled candidates:** regions drawn on
  the cluster canvas (from v1.24) and a client's `seen` index in the inspector
  (from v1.25), both pointed at v1.26, were left out for scope: neither concerns
  time (ADR-0037's scope; the axis already shows each server's region letter and
  every held read with the index it waits for). New candidates from its ADR:
  messages on the axis (a sequence diagram), lanes for commit indexes or
  configurations, saving the recording ahead, and snapshots of state for a
  faster click back in long runs.
- [x] v1.27 **disk faults:** durable writes that are not atomic or are lost.
  Done: [ADR-0038](../05-decisions/0038-disks-and-lost-writes.md), an opt-in
  disk per server (`disk=TICKS`) whose writes sync after a delay, a crash that
  loses or tears (`torn=on`) the unsynced writes, the rule that a server
  persists before it answers (the default; the leader's self-count and, from
  the plan audit, the candidate's self-vote), answering early (`persist=later`)
  with halts at two named checks only, the monitor following each disk,
  `metrics disk`, disks in cluster lines, the demos, `lab`, scripts, and the
  walkthrough, the `power-loss writes|election` demo, `DISK` marks on the time
  axis, tests, four fixtures, and the
  [v1.27 journal](../07-journal/2026-11-04-v1.27-disk-faults.md);
  [EXP-0042](../06-experiments/EXP-0042-disks-and-lost-writes.md) (H0–H4 and H6
  supported, H5 not), the probe and the gate in
  [verification](../01-project/verification.md). New candidates from its ADR: recovery that knows it
  lost data (rejoining with a new identity, §3.8; abstaining from votes until
  caught up, §11.7.3; protocol-aware recovery from replicas, FAST 2018),
  corruption and latent sector errors, the leader's parallel write (§10.2.1), a
  disk that writes at a rate or reorders, a laboratory control that cuts every
  server's power at once, and a halted server drawn as stopped. Observed by the
  builder and the build audit (B27-m2), pre-existing: with no leader, once the
  toolbar's clock label outgrew its width at t=0, when the window was packed, the
  toolbar's last button (Send to selected) wrapped onto a second row the one-row
  toolbar did not show. Fixed in a correction commit before v1.28's ADR: the
  toolbar takes as many rows as its buttons need (`ToolbarLayout`, with a
  headless layout test; [v1.28 journal](../07-journal/2026-11-10-v1.28-run-files.md)).
- [x] v1.28 **replayable runs from files:** an event schema for persisted runs.
  Done: [ADR-0039](../05-decisions/0039-replayable-runs-from-files.md), a
  run's inputs as data: the network keeps its driver's calls in order (runs to
  a tick, merged when consecutive, and the six controls), a cluster keeps how
  it was built, and a `chronos-run/1` file holds the build, the setup, the
  calls, the end, events, draws by domain, and the trace or its SHA-256, sealed
  by the file's SHA-256 and read strictly (resealed edits refused where they
  break the written form, files that could not run refused); `record`, `replay`
  (exit 0, 1, 2), `replay-check`; the laboratory's `lab FILE.run`, `out=FILE`,
  and Save run; the walkthrough; tests, four fixtures and two exit-status
  files, and the [v1.28 journal](../07-journal/2026-11-10-v1.28-run-files.md);
  [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md) run (H1–H4, C1, and
  C2 supported), the probe and the gate in
  [verification](../01-project/verification.md). New candidates from its ADR:
  a log of a run's events that re-drives one node without the network
  (record-and-replay debugging), replay across builds as a regression check,
  failed runs as files, `out=FILE` on the demos' command lines, and opening a
  demo's run in the laboratory. A small cleanup the probe found: `RaftCluster`
  and `ClusterSetup` both refuse a client on an unknown node and a spare that is
  not a server, so the first checks are redundant (the earlier mutants K4 and
  K5 survive as equivalent).

## Chosen (2026-11-17: "start", after the suggestion of a milestone to defend)

- [x] v1.29 **ready to defend:** [ADR-0040](../05-decisions/0040-ready-to-defend.md),
  the gate in [verification](../01-project/verification.md). No new behaviour: a core study path of about twenty items, a code map, the
  presentation refreshed for v1.28, the status note's per-milestone history in
  its own note, and the duplicate checks explained (kept, not removed).

## Chosen (2026-12-14: rewrite in Rust, "full rewrite, keep both")

- [ ] **A parallel Rust port**, [ADR-0041](../05-decisions/0041-rust-port.md):
  `rust/`, std only, each command checked byte for byte against the Java
  fixtures. R1 (engine, `ordering`), R2 (network, `flood`), R3 (Raft core,
  `raft`), R4 (`replicate`, `partition`, `stale-leader`), R5 (PreVote,
  CheckQuorum), R6 (clients on the network, `client`), R7 (reads at the
  leader, `stale-read`), R8 (leadership transfer, `handover`), R9
  (snapshots and log compaction, `catch-up`), R10 (membership changes,
  `membership`), R11 (client features, `pipeline`, `readers`), R12
  (session expiry, `sessions`), R13 (lease reads, `drift`), and R14 (one
  probe round for many reads, `batchreads=on`), R15 (FIFO client order,
  `fifo=on`), R16 (sessions continued, `retried=on`, `maxsessions=N`),
  R17 (catching up ahead and joint consensus, `add-ahead`, `replace`,
  `replace-joint`), R18 (transfers to an automatic target, `handover
  auto`, `down-target`, `down-auto`), and R19 (message sizes and chunked
  snapshots, `wide=on`, `bandwidth=B`, `chunk=C`, `anchor=on`), R20
  (serializable reads, `readers serializable`), R21 (reads that follow
  what a client has seen, `read-back`, `seen=on`), and R22 (disk faults,
  `power-loss`, `disk=`, `persist=`, `torn=`) done, so every demo and demo
  option runs in Rust; R23 (the experiment runner, `experiment` and
  `timeline`, with v1.14's `series confirmed` and v1.20's `series
  committing`) and R24 (lab scripts, the headless session, `script`, and
  plans that name lab scripts) and R25 (the read model and time axis,
  `axis` and `axis-check PLAN`) and R26 (charts drawn with the standard
  library, build provenance, evidence manifests, and `report`, `charts`,
  `axis-check PLAN DIR`, `verify-evidence`, `provenance`; ADR-0042) and R27
  (run files: `record`, `replay`, and `replay-check`, each build replaying
  the other's files; ADR-0043) and R28 (`render` drawn by the port's own
  `picture` module, and `lab` as a terminal laboratory over Java's ported
  controller; ADR-0044) done, so every Java command has a Rust counterpart.
- **IntelligenceOS** ([ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md)):
  - [x] I1: integration document, parity verification report, ComputeMesh and
    CodeProof read from source.
  - [x] I2: `chronos-scenario/1` and JSON trace and invariant reports
    ([ADR-0046](../05-decisions/0046-scenario-interface-and-reports.md)).
  - [x] I3: ComputeMesh 1.2.1 model with its eleven invariants and faults
    ([ADR-0047](../05-decisions/0047-computemesh-model.md),
    [EXP-0044](../06-experiments/EXP-0044-computemesh-model.md)). Worth testing
    on the real code later (not Chronos work): a power cut with
    `synchronous=NORMAL`, and a SIGKILL of a worker process with running tasks.
  - [x] I4: CodeProof acceptance reports (schema 1.0.0, `observed`, unsealed)
    and regression contracts from saved counterexamples
    ([ADR-0048](../05-decisions/0048-codeproof-acceptance-reports.md),
    [EXP-0045](../06-experiments/EXP-0045-codeproof-acceptance.md)). For the
    owner, not Chronos work: a holder of an evidence key may seal the reports
    in CodeProof's pipeline; until then a policy should not treat them as
    signed.
  - [x] I5: bounded fault exploration, minimization, and a seeded fault
    benchmark suite
    ([ADR-0049](../05-decisions/0049-fault-exploration-and-minimization.md),
    [EXP-0046](../06-experiments/EXP-0046-fault-benchmarks.md)). Later, if
    wanted: a generator that writes space files with drawn schedules, ddmin
    for long fault lists, and more minimization passes (moving a fault later,
    merging submissions).
  - [x] I6: Reliability Studio specification over IntelligenceOS evidence
    envelopes ([ADR-0050](../05-decisions/0050-reliability-studio-and-envelopes.md),
    [EXP-0047](../06-experiments/EXP-0047-intelligenceos-envelopes.md)). For
    IntelligenceOS's maintainers, not Chronos work: the Rehearsal views, a
    `chronos` engine in the capability register, and a way for posture to set
    simulation records aside.
  - [x] Owner's answers recorded and the shared contract
    `chronos.simulation-evidence/1` proposed
    ([ADR-0051](../05-decisions/0051-shared-simulation-evidence-contract.md)).
  - [x] Marioiubas/intelligenceos#12 (posture groups, contracts, `chronos`
    registration) was merged from the owner's account on 2026-12-25, as
    `2e02f52`. Chronos knows of no review record for it.
  - [ ] Later, as its own reviewed milestone: the Reliability Studio views and
    an artifact store.
  - [x] D1: `predict` and `compare`, `chronos-prediction/1`,
    `chronos-observation/1`, `chronos-differential/1`, four scenario families
    and two hand-written fixtures
    ([ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md)).
  - [x] D2: the harness in ComputeMesh's tree (`tests/differential/`, draft
    pull request Marioiubas/computemesh#16, never merged by an agent), one
    smoke run per area
    ([EXP-0048](../06-experiments/EXP-0048-computemesh-differential-smoke.md)).
  - [x] D3: the cancellation and worker-loss campaign, with SIGSTOP/SIGCONT,
    ten runs each and no discrepancy
    ([EXP-0049](../06-experiments/EXP-0049-computemesh-cancel-and-worker-loss.md)).
  - [x] D4: the stale-lease and publication campaign, ten runs each, and a
    control that traced stale-partition's discrepancy to the harness's join
    race ([EXP-0050](../06-experiments/EXP-0050-computemesh-stale-leases-and-publication.md)).
  - [x] D5: every discrepancy triaged (all harness errors, so no regression
    contract), and a confirmation run at the final harness with 0
    discrepancies ([EXP-0051](../06-experiments/EXP-0051-computemesh-differential-summary.md)).
    Whether to document that a restart rerun repeats `CMESH_ATTEMPT` is the
    ComputeMesh owner's call.
  - [x] Owner questions 4–5 answered (ADR-0052). For Q5, the harness's CI keeps
    an artifact bundle on success and failure: draft pull request
    Marioiubas/computemesh#16, `cfa120d`.
  - [ ] A differential campaign against ComputeMesh 1.3.0-rc.3
    ([ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md),
    accepted 2026-12-20): E1 the rc.3 pin, E2 the harness on rc.3 (a new
    ComputeMesh draft pull request), E3 an exit-code property and
    `not_modelled`, E4 services in the model, E5 the campaign on macOS and
    Linux, E6 triage. D-1 and D-2 reported at once as preliminary findings
    ([EXP-0052](../06-experiments/EXP-0052-computemesh-1.3-preliminary-findings.md)).
    E1 done: the rc.3 pin and both names
    ([EXP-0053](../06-experiments/EXP-0053-computemesh-1.3-rc3-pin.md)). E2 done on Linux: draft pull
    request Marioiubas/computemesh#17
    ([EXP-0054](../06-experiments/EXP-0054-computemesh-1.3-harness.md)); macOS needs the owner's
    host. E3 done: `chronos-observation/2` and `not_modelled`
    ([EXP-0055](../06-experiments/EXP-0055-computemesh-exit-code-not-modelled.md)). E4 done: services
    in the rc.3 model, s1–s6 and s8, seven §4.4 scenarios
    ([EXP-0056](../06-experiments/EXP-0056-computemesh-1.3-services-model.md)). E5 done on
    Linux: ten runs per scenario, here and in CI, harness `9b1ad88`
    ([EXP-0057](../06-experiments/EXP-0057-computemesh-1.3-campaign.md)); macOS done on the
    owner's Mac (harness `ab4f82b`). E6 done: triage
    ([EXP-0058](../06-experiments/EXP-0058-computemesh-1.3-triage.md)); no confirmed kind 4, so no
    contract. E6-4 turned out to be a harness error (fixed in `4dee6b2`, with a standalone
    CM13-01 test). E6-2 fixed under `computemesh-1.3.0-rc.3+m2`
    ([ADR-0054](../05-decisions/0054-computemesh-rc3-model-revision-2.md),
    [EXP-0059](../06-experiments/EXP-0059-computemesh-rc3-m2.md)); the harness's s1 was tightened
    (`d54a11d`, ADR-0054's question 3); E6-1 closed by a
    declared sweep and a guard scenario ([ADR-0055](../05-decisions/0055-computemesh-cancel-kill-sweep.md),
    [EXP-0060](../06-experiments/EXP-0060-computemesh-cancel-kill-sweep.md)).
  - [ ] Open acceptance concern (owner, 2026-12-21: "A passing rerun does not establish that process
    cleanup is correct"): `health_check_processes_do_not_outlive_their_check` fails 3 in 29 on rc.4–rc.9's
    test file, always case 1 ([EXP-0061](../06-experiments/EXP-0061-computemesh-rc9-reconciliation-and-windows.md)).
    Diagnostic done (draft PR #30): 390 trials clean, and the one failure caught was a stale file with no live
    writer, so the evidence points to the test. Open until the owner or maintainer decides; a test fix is theirs.
  - [ ] rc.9 campaign (ADR-0059, accepted): G1 done (EXP-0062). By the owner's choice the rc.9
    model and its record (ADR-0062, EXP-0063) are on `claude/computemesh-1.3.0-rc.9-campaign`.
    - [x] Linux and macOS: 190 of 190 real runs on each, identical; `s3c` passed in all 240 service
      runs, no real defect.
    - [ ] Independent review of the rc.9 model and harness.
    - [x] An ADR that unifies the two services models (this branch's rc.3 one and the other
      line's rc.4–rc.9 one), with the renumbering and G3's provenance lines. Accepted as
      [ADR-0063](../05-decisions/0063-one-computemesh-services-model.md).
      - [x] U1, the baseline ([EXP-0065](../06-experiments/EXP-0065-baseline-before-the-merge.md)).
      - [x] U2, the merge and the rule table
        ([EXP-0066](../06-experiments/EXP-0066-one-model-same-outputs.md)).
      - [x] U3, the documents: done in the same merge commit, because the merged code cites the
        new numbers.
      - [x] U4: the 14 pairs of EXP-0064 as tests (`rust/tests/model_pairs.rs`).
      - [ ] Found by the merge, for a later `+m2` revision of rc.4 to rc.9: a batch job that gets
        a lost service's id is counted as replica starts (EXP-0066).
    - [ ] rc.9 checks s1 to s6 ([ADR-0064](../05-decisions/0064-computemesh-rc9-service-checks.md),
      accepted 2026-12-22), as `computemesh-1.3.0-rc.9+m2`:
      - [x] C1: the row, three rules, the check corrections, `model=` and the tests.
      - [x] C2: seven copied and three new scenarios in `rust/differential/rc9-m2/`, 22
        predictions, and [EXP-0067](../06-experiments/EXP-0067-computemesh-rc9-m2-predictions.md).
      - [x] A sweep for `replica-coordinator-restart`, where one tick decides whether `restarts` is
        2 or 4: none, by the owner's decision (ADR-0065).
      - [ ] C3: real runs on 1.3.0 final (`v1.3.0` = `95f7339`), accepted 2026-12-22 as
        [ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md):
        - [x] C3a: the name `computemesh-1.3.0`, the held disk, 23 scenarios and predictions
          ([EXP-0068](../06-experiments/EXP-0068-computemesh-1.3.0-predictions.md)).
        - [x] C3b: the harness, draft
          [computemesh#36](https://github.com/Marioiubas/computemesh/pull/36), with tests of its
          judges and one trial run per scenario. It confirms each failed commit from the log.
        - [x] C3c: ten runs of each scenario on Linux: 230 completed, no discrepancy. The bundles
          expire on 2027-03-22.
        - [x] C3d: the same on the owner's Mac: 230 completed, the same verdicts as Linux.
        - [x] C3e: compare, triage, all 460 observations archived here, and
          [EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md).
      - [x] Finding C1-1: after a stop that failed to commit, a restart leaves its replica
        cancelled for good. An ordinary running replica is enough. It happened on the released 1.3.0 in all
        20 campaign runs of `service-stop-not-saved` (EXP-0069), with one replica: the service ends stopped although
        the stop was reported as failed. ComputeMesh documents the opposite (kind 4).
        - [x] Reported: draft [computemesh#42](https://github.com/Marioiubas/computemesh/pull/42), three failing
          tests and the CodeProof rule. 1.4.0 and batch jobs are affected too.
        - [x] The maintainer changed the code: [`c5da8ee`](https://github.com/Marioiubas/computemesh/commit/c5da8ee670f34694161bb7f391c5d18aa6f0e460) on ComputeMesh's `main`, after 1.4.0 and not
          released yet. #42's three tests pass on it, unchanged.
        - [x] #42 closed without merging (2026-12-23, on the owner's word). `main` has its tests.
        - [x] ComputeMesh has released the fix, in 1.4.1. Tested at 1.7.0 ([ADR-0078](../05-decisions/0078-computemesh-1.7.0-restart-repair.md), [EXP-0123](../06-experiments/EXP-0123-computemesh-1.7.0-campaign.md)): it holds
          in 309 of 310 runs, and corpus entry C1-1 has a fixed side.
        - [ ] The owner pastes the [report](../06-experiments/computemesh-1.7.0-report.md) to ComputeMesh: after a failed stop, the clean-up of finished jobs deletes the service for good (`C1-2`). Then a model with that clean-up
          under a new name, and a corpus entry.
      - [ ] Ask ComputeMesh's maintainer whether `restarts` may count a failed start that the
        coordinator never heard of (`s3c-restart-bound`).
      - [ ] Phase 2, one toolkit for several repositories
        ([ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md), accepted 2026-12-23), P1 to P6.
        - [x] P1: a negative control for every check ([EXP-0070](../06-experiments/EXP-0070-negative-controls.md)).
        - [x] `i7` missed a cancelled job assigned again after a restart. Corrected as `computemesh-1.3.0+m2`
          ([ADR-0067](../05-decisions/0067-i7-across-restarts.md)).
        - [x] P2: one interface for both targets, `rust/src/target/`, and `observation-check`. No output changed.
        - [x] The Sandbox drafts (#3, #5) were closed on the owner's word; the campaign is ADR-0070.
        - [x] P3: `minimize passes=2` ([EXP-0071](../06-experiments/EXP-0071-minimize-by-component.md)).
        - [x] P4: `chronos-space/2` and coverage ([EXP-0072](../06-experiments/EXP-0072-generated-schedules.md)).
        - [x] `s5` misjudged a replica that ends in the tick it starts. Corrected as `computemesh-1.3.0+m3`
          ([ADR-0068](../05-decisions/0068-s5-counts-the-first-report.md)).
        - [ ] For ComputeMesh's maintainer: may `restarts` also count a failed start that the coordinator heard of and
          did not save before it restarted?
        - [x] P5: `rust/corpus/` and `corpus-check`.
        - [x] P6, the campaign file ([EXP-0073](../06-experiments/EXP-0073-campaign-file.md)).
        - [x] `chronos-campaign/1` proposed as draft [IntelligenceOS#17](https://github.com/Marioiubas/intelligenceos/pull/17), "no consumer yet".
        - [ ] For the owner: what reads a campaign first? Until then the proposal is not merged.
        - [x] Phase 3: an ADR for the first campaign, CodeProof, is drafted
          ([ADR-0069](../05-decisions/0069-codeproof-log-campaign.md)), and accepted.
          - [x] L1: the model `codeproof-log-1.0.0-rc.5` ([EXP-0074](../06-experiments/EXP-0074-codeproof-log-model.md)).
          - [x] The [private report](../06-experiments/codeproof-log-private-report.md) was dropped by the owner for a public draft pull request.
          - [x] L2: the harness, draft [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63) ([EXP-0076](../06-experiments/EXP-0076-codeproof-log-harness.md)).
          - [x] L3: generated schedules and 33 predictions ([EXP-0075](../06-experiments/EXP-0075-codeproof-log-predictions.md)).
          - [x] L3: the [campaign file](../../rust/campaigns/codeproof-1.0.0-rc.5-log.json), before the first run.
          - [x] L4: the 330 runs in CI, no discrepancy ([EXP-0077](../06-experiments/EXP-0077-codeproof-log-campaign.md)).
          - [x] L5: triage, minimal counterexamples, corpus entries `CPL-1` and `CPL-2`, and a [report](../06-experiments/codeproof-log-report.md) [posted on codeproof#63](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8028481669)
            ([EXP-0078](../06-experiments/EXP-0078-codeproof-log-triage.md)).
          - [x] The owner decided: causes 1 to 4 are fixed in CodeProof rc.8, and rc.7 corrects its documents
            ([ADR-0069](../05-decisions/0069-codeproof-log-campaign.md#l5-the-triage)).
          - [x] When rc.8 has the fix (done at rc.14, ADR-0077): its commit, a new model name in which `l3` and `l7b` are invariants, predictions, an adapted harness, a campaign file and its
            runs. Then `CPL-1` and `CPL-2` get a fixed side, and causes 3 and 4 get entries.
          - [x] codeproof#63's description said the double takeover "needs long pauses". Corrected.
          - [x] For that model (done, ADR-0077), from the [AI review](../06-experiments/ai-review-codeproof-log.md): `l4` for an `INVALID` log, the file before the first entry, failed writes, and a
            logged append that exits 2.
          - [x] The harness does not know an empty log, which CodeProof creates before its first entry. The new harness `tests/chronos-log-rc14/` does.
          - [x] The workflow in codeproof#63 runs the known scenarios 3 times again (`b3c292d`).
        - [ ] After CodeProof 1.0.0: a second ADR for evidence freshness and the gate.
        - [ ] Phase 3, second campaign: Sandbox ([ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md), accepted).
          - [x] S1: the model, 15 checks with controls, 31 scenarios ([EXP-0079](../06-experiments/EXP-0079-sandbox-authority-model.md)), and the
            [private report](../06-experiments/sandbox-authority-private-report.md) on T1 to T6.
          - [x] The owner wants T1 to T6 repaired first. The [repair prompt](../06-experiments/sandbox-authority-repair-prompt.md) is written.
          - [x] Sandbox's session repaired T1 to T4 and T6 in a local commit, `5b294e4`. It holds on Linux, and has a model of its own
            ([EXP-0080](../06-experiments/EXP-0080-sandbox-repair-linux.md)).
          - [x] The owner decided: T7 and T8 first; T5 as option B (end the attempt, do not call it revoked); then a pull request with an AI review.
          - [ ] AI reviews of what waited for a person: the ComputeMesh, CodeProof and Sandbox campaigns ([ADR-0071](../05-decisions/0071-ai-review-counts.md)).
            - [x] CodeProof ([answers](../06-experiments/ai-review-codeproof-log.md)) and ComputeMesh ([answers](../06-experiments/ai-review-computemesh-services.md)).
            - [x] Sandbox ([answers](../06-experiments/ai-review-sandbox-authority.md)): T9, T10 and T11 are new, and T7 is wider.
          - [ ] The next ComputeMesh harness (none of this is in the one for 1.7.0): a replica that came back is ready and alive, `durable` is recorded, `run.sh` ends processes by their id, no violation ends as "inconclusive", s3 connects to endpoints, s5 counts failures, s2 after a stable run, and faults put into
            ComputeMesh as a test of the harness.
          - [x] The owner decided: T9, T10 and T11 are repaired in the same step.
          - [x] CodeProof's corrections are [posted on codeproof#63](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8042770823).
          - [x] The owner pasted the [follow-up](../06-experiments/sandbox-authority-followup.md) and brought back `0c6b0cf`.
          - [x] Trials by hand on Linux ([EXP-0081](../06-experiments/EXP-0081-sandbox-second-repair-linux.md)): T1 to T11 hold; T12 is left.
          - [x] AI review of `0c6b0cf` ([answers](../06-experiments/ai-review-sandbox-second-repair.md)): ready with corrections; T13 to T15 are more.
          - [x] The owner decided: T12 to T15 are repaired before the pull request.
          - [x] [Third request](../06-experiments/sandbox-authority-third-request.md) (T12 to T15) repaired in `66b7442` and tested on Linux, also with aggregate limits ([EXP-0082](../06-experiments/EXP-0082-sandbox-third-repair-linux.md)): all hold; T16 is new.
          - [x] AI review of `66b7442` ([answers](../06-experiments/ai-review-sandbox-third-repair.md)): ready with corrections; T16 again, and T17 and T18, both older.
          - [x] The owner decided: T16 to T18 are repaired before the pull request.
          - [x] The owner pasted the [fourth request](../06-experiments/sandbox-authority-fourth-request.md) and brought back `f70807d`. Tested on Linux ([EXP-0083](../06-experiments/EXP-0083-sandbox-fourth-repair-linux.md)): T1 to T18 hold.
          - [x] AI review of `f70807d` ([answers](../06-experiments/ai-review-sandbox-fourth-repair.md)): ready with six small corrections.
          - [x] The owner decided: the draft pull request is published after the small corrections.
          - [x] The owner pasted the [fifth request](../06-experiments/sandbox-authority-fifth-request.md): the draft [Sandbox pull request 27](https://github.com/Marioiubas/sandbox/pull/27) is open, head `6ef747d`. Tested on Linux ([EXP-0084](../06-experiments/EXP-0084-sandbox-draft-pull-request-linux.md)).
          - [x] The AI review of what changed since `f70807d` ([answers](../06-experiments/ai-review-sandbox-draft-pull-request.md)): ready with corrections. Sandbox's CI on `6ef747d` is green, `tiers` too.
          - [x] The owner pasted the [sixth request](../06-experiments/sandbox-authority-sixth-request.md): `a207ee2`. It holds on Linux. The pull request is merged, `main` is at `4ede5de`.
          - [x] AI review of `a207ee2`, after the merge ([answers](../06-experiments/ai-review-sandbox-last-commit.md)): good with corrections.
          - [x] **Third model,** of the merged commit `4ede5de` ([EXP-0085](../06-experiments/EXP-0085-sandbox-merged-model.md)), and its [AI review](../06-experiments/ai-review-sandbox-merged-model.md). It shows T19 to T21, private.
          - [x] The owner decided on 2026-12-25: T19 to T21 are repaired before S2.
          - [x] The owner pasted the [eighth request](../06-experiments/sandbox-authority-eighth-request.md): `e0d1d84`, private. It holds on Linux ([EXP-0086](../06-experiments/EXP-0086-sandbox-fifth-repair-linux.md)); [AI review](../06-experiments/ai-review-sandbox-fifth-repair.md): nothing blocks it.
          - [x] The owner decided on 2026-12-26: publish it as a draft pull request.
          - [x] The owner pasted the [ninth request](../06-experiments/sandbox-authority-ninth-request.md): Sandbox pull request 33, last commit of the repair `169912a`. It holds on Linux (EXP-0086). The owner merged it on 2026-12-26 (`1252ed7`).
          - [x] **Fourth model,** of `169912a` ([EXP-0087](../06-experiments/EXP-0087-sandbox-row-on-model.md)), and its [AI review](../06-experiments/ai-review-sandbox-row-on-model.md): nothing found.
          - [x] T20 for a capability on the real program (EXP-0086).
          - [ ] T19 to T21 on macOS.
          - [x] Then the draft pull request in Sandbox, and an AI review by an agent that wrote neither side. It is labelled as an AI review, and the
            owner needs no human one. No merge without the owner.
          - [x] S2: the harness, [Sandbox pull request 34](https://github.com/Marioiubas/sandbox/pull/34), merged 2026-12-26 ([EXP-0088](../06-experiments/EXP-0088-sandbox-authority-harness.md)), and two [AI reviews](../06-experiments/ai-review-sandbox-harness.md).
            - [x] GitHub's runs at `be1aecf` compared: no discrepancy.
            - [ ] CodeProof's own test `a_lock_on_a_file_that_was_replaced_does_not_count` fails now and then, a fault of the test ([comment with a patch](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8092505894)). CodeProof's to repair.
          - [x] S3: 46 scenarios, 132 predictions, three campaign files ([EXP-0089](../06-experiments/EXP-0089-sandbox-predictions.md)), and two [AI reviews](../06-experiments/ai-review-sandbox-predictions.md). Two of EXP-0079's eight untried predictions are in it; the harness cannot make the other six.
          - [x] S4: ten runs for each on GitHub, 1,320 in all, no discrepancy ([EXP-0090](../06-experiments/EXP-0090-sandbox-campaign-runs.md)).
          - [x] S5: reviewed by another AI agent, three corpus entries `SB-1` to `SB-3`, and a [report](../06-experiments/sandbox-authority-report.md) ([EXP-0091](../06-experiments/EXP-0091-sandbox-campaign-triage.md)).
          - [x] The test that the report suggests: [Sandbox pull request 39](https://github.com/Marioiubas/sandbox/pull/39), merged 2026-12-26 on the owner's word.
          - [x] A model of Sandbox's newest `main`, `5cf2305`, after its pull request 36 ([EXP-0092](../06-experiments/EXP-0092-sandbox-once-model.md)). Nothing was found.
        - [ ] Third campaign: NeuralSurgeon ([ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md)), accepted 2026-12-27.
          - [x] The owner's answers to its five questions: as recommended.
          - [x] A [repair request](../06-experiments/neuralsurgeon-repair-request.md) for NeuralSurgeon, with 11 tests that fail.
          - [x] NeuralSurgeon's repair, `563ab3f` and `55b9143`, and its test on Linux ([EXP-0093](../06-experiments/EXP-0093-neuralsurgeon-repair-linux.md)): it holds.
          - [x] T10, two optimizers ([second request](../06-experiments/neuralsurgeon-second-request.md)), repaired at `4ca0d92`, and its test ([EXP-0094](../06-experiments/EXP-0094-neuralsurgeon-two-optimizers-linux.md)): it holds.
          - [x] T11 and T12, leftover gradients ([third request](../06-experiments/neuralsurgeon-third-request.md)), repaired at `6264cbb`, and their test ([EXP-0095](../06-experiments/EXP-0095-neuralsurgeon-leftover-gradients-linux.md)): they hold.
          - [x] The owner merged NeuralSurgeon pull request 12 on 2026-12-27: `de4f368`.
          - [x] N1: the model, before and after the repairs ([EXP-0096](../06-experiments/EXP-0096-neuralsurgeon-run-record-model.md)).
          - [x] NeuralSurgeon repaired T13 and T14 ([fourth request](../06-experiments/neuralsurgeon-fourth-request.md)), merged as `a823496`. Tested on Linux ([EXP-0097](../06-experiments/EXP-0097-neuralsurgeon-early-end-linux.md)).
          - [x] NeuralSurgeon repaired T15 and T16 ([fifth request](../06-experiments/neuralsurgeon-fifth-request.md)), merged as `1c74c4f`. Tested on Linux ([EXP-0098](../06-experiments/EXP-0098-neuralsurgeon-findings-file-linux.md)).
          - [x] A third model, `neuralsurgeon-run-1c74c4f`, reviewed and corrected ([EXP-0099](../06-experiments/EXP-0099-neuralsurgeon-settled-model.md)).
          - [x] NeuralSurgeon repaired T17 to T19 ([sixth request](../06-experiments/neuralsurgeon-sixth-request.md)), merged as `afa2700`. Tested on Linux ([EXP-0101](../06-experiments/EXP-0101-neuralsurgeon-last-steps-linux.md)).
          - [x] N2: a harness in NeuralSurgeon, draft pull request [Marioiubas/NeuralSurgeon#16](https://github.com/Marioiubas/NeuralSurgeon/pull/16) ([EXP-0100](../06-experiments/EXP-0100-neuralsurgeon-harness.md)). Built and reviewed, and its Linux CI passes. A draft; not to be merged without the owner's word.
          - [x] Commits with 64 digits in campaign files and in the regression corpus: second versions of both formats ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md)), and the draft pull request [Marioiubas/intelligenceos#20](https://github.com/Marioiubas/intelligenceos/pull/20).
          - [x] A fourth model, `neuralsurgeon-run-afa2700`, reviewed and corrected ([EXP-0102](../06-experiments/EXP-0102-neuralsurgeon-kept-model.md)). It found T20.
          - [ ] Tell NeuralSurgeon about T20, if the owner wants to. A sentence in its `FORMAT.md` would do.
          - [x] N3: 163 scenarios, 222 predictions and two campaign files, committed before any run ([EXP-0103](../06-experiments/EXP-0103-neuralsurgeon-predictions.md)), corrected after an [AI review](../06-experiments/ai-review-neuralsurgeon-predictions.md). The reviewer looked three times and says that the runs may start. The campaign file is a fixture in [Marioiubas/intelligenceos#20](https://github.com/Marioiubas/intelligenceos/pull/20).
          - [x] N4: 2,220 runs of the real program ([EXP-0104](../06-experiments/EXP-0104-neuralsurgeon-campaign-runs.md)). No check fails at `afa2700`; four scenarios do not agree with their predictions.
          - [x] N5: the causes confirmed by trials, an [AI review](../06-experiments/ai-review-neuralsurgeon-campaign-runs.md) of the runs, the harness repaired, seven entries in the corpus, and a [report](../06-experiments/neuralsurgeon-campaign-report.md) for the owner to paste ([EXP-0105](../06-experiments/EXP-0105-neuralsurgeon-campaign-triage.md)).
          - [ ] For a later model or campaign of NeuralSurgeon: refuse Ctrl-C without a scheduler, give more scenarios a bad step, and name for each repair a scenario that fails without it.
        - [ ] Fourth campaign: Constellation's executor ([ADR-0075](../05-decisions/0075-constellation-executor-campaign.md)), accepted 2026-12-29.
          - [x] The owner's answers to its five questions: as recommended.
          - [x] A [repair request](../06-experiments/constellation-repair-request.md) for Constellation, with six tests that fail and a guard.
          - [x] Constellation's repair, and its test on Linux ([EXP-0106](../06-experiments/EXP-0106-constellation-repair-linux.md)). T6 is reported to the owner.
          - [x] A [second request](../06-experiments/constellation-second-repair-request.md) for T6, with three tests that fail and a guard.
          - [x] Constellation's repair of T6, and its test on Linux ([EXP-0107](../06-experiments/EXP-0107-constellation-t6-linux.md)).
          - [x] The owner merged Constellation's pull request 2: `b899cec`, with the files of `f38e3d1`.
          - [x] K1, the model, before and after the repair ([EXP-0108](../06-experiments/EXP-0108-constellation-executor-model.md)), corrected after an [AI review](../06-experiments/ai-review-constellation-model.md).
          - [ ] T7, a gap in Constellation's documents that is not dangerous: its maintainer decides.
          - [x] K2, the harness, as the draft [Marioiubas/constellation-phase0#3](https://github.com/Marioiubas/constellation-phase0/pull/3), corrected after two rounds of an [AI review](../06-experiments/ai-review-constellation-harness.md) ([EXP-0109](../06-experiments/EXP-0109-constellation-harness.md)).
          - [x] K3: 246 schedules with 474 predictions, committed before any run ([EXP-0110](../06-experiments/EXP-0110-constellation-predictions.md)), corrected after three rounds of an [AI review](../06-experiments/ai-review-constellation-predictions.md). Both wishes from K2 are met.
          - [x] K4: 9,890 runs of the real executor, all as predicted ([EXP-0111](../06-experiments/EXP-0111-constellation-campaign-runs.md)). "Not observable" is counted there.
          - [x] K5: an [AI review](../06-experiments/ai-review-constellation-campaign-runs.md) of the runs, nine entries in the corpus, and a [report](../06-experiments/constellation-campaign-report.md) for the maintainer ([EXP-0112](../06-experiments/EXP-0112-constellation-campaign-triage.md)). The campaign is finished.
          - [ ] T7, and whether a run may fail with every output there: Constellation's maintainer decides.
          - [ ] Optional, on the owner's word: a new revision of the harness with prices that know nothing of faults, an error that is no device's fault, NaN, and an operation whose result nobody uses; with new schedules and predictions.
        - [ ] Phase 3, fifth campaign, IntelligenceOS ([ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md), accepted 2026-12-31).
          - [x] Trials by hand at `209ae9f`: ten findings, in a private report for the owner.
          - [x] The owner accepted it, with all recommended answers.
          - [x] A repair request with 18 tests, of which 13 fail. It is private and with the owner.
          - [x] IntelligenceOS's repair at `763883e` (its draft pull request 21), tested on Linux ([EXP-0113](../06-experiments/EXP-0113-intelligenceos-repair-on-linux.md)): it holds, with two gaps.
          - [x] Both gaps are repaired at `297a85b`, tested on Linux (EXP-0113).
          - [x] Merged as `f9a021b` on the owner's word.
          - [x] The ten findings and both gaps are in ADR-0076 and EXP-0113.
          - [x] W1: the model, 18 checks, 29 scenarios, and an [AI review](../06-experiments/ai-review-intelligenceos-model.md) ([EXP-0114](../06-experiments/EXP-0114-intelligenceos-control-model.md)).
          - [ ] For IntelligenceOS's maintainer: data or age that change between a deployment's look and its record (`w1` at `f9a021b`, EXP-0114).
          - [x] W2: the harness, 68 scenarios, 97 damaged copies, and an [AI review](../06-experiments/ai-review-intelligenceos-harness.md) ([EXP-0115](../06-experiments/EXP-0115-intelligenceos-control-harness.md)). Draft pull request IntelligenceOS#23. Its CI is green.
          - [x] Before W3: corrected models `+m2` that take the time of a record before they wait to write it ([EXP-0116](../06-experiments/EXP-0116-intelligenceos-record-times.md)).
          - [x] W3: 617 scenarios and 1,204 predictions, committed before any run, with corrected models `+m3` and a corrected harness ([EXP-0117](../06-experiments/EXP-0117-intelligenceos-control-predictions.md), [AI review](../06-experiments/ai-review-intelligenceos-predictions.md)).
          - [ ] For IntelligenceOS's maintainer: without `max_age` an evaluation from the future counts, although `ARCHITECTURE.md` and `INTEGRATION_SPEC.md` promise otherwise without that condition (EXP-0117).
          - [x] W4: 12,040 runs on the real program; 616 of 617 scenarios as predicted ([EXP-0118](../06-experiments/EXP-0118-intelligenceos-control-runs.md)).
          - [x] W5: an [AI review](../06-experiments/ai-review-intelligenceos-runs.md) of the runs, the triage, `IO-1` to `IO-11`, and the [report](../06-experiments/intelligenceos-campaign-report.md) ([EXP-0119](../06-experiments/EXP-0119-intelligenceos-campaign-triage.md)).
          - [ ] The owner pastes the report. IntelligenceOS's maintainer decides about two gaps and three questions. A repair gets a new model.
          - [x] A fourth revision of the model (`+m4`), whose control API takes the next request before the answer to the one before is out, and the harness with the same rule (EXP-0119).
          - [ ] On the owner's word: checks that compare what a record says with what was done: the model of a request, the policy of a deployment, the health page, an error of the model server. They are new checks, with new predictions (finding 4 of the review).
        - [x] On the owner's word (2027-01-02): a predicted measurement or exit code that is missing, and a check that is `not_observable`, are a gap in campaign files of version 3, unless the file said so before the runs ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2027-01-02-what-nobody-saw), [EXP-0124](../06-experiments/EXP-0124-what-campaigns-passed-over.md)).
          - [ ] On the owner's word: propose `chronos-campaign/3` in IntelligenceOS as a draft, on top of the one for version 2.
          - [ ] Before a next campaign on ComputeMesh: let the harness write exit codes (`chronos-observation/2`), and settle `h4`, `s2` and `s5`, which the model always judges and the harness sometimes cannot. On Sandbox: `b4`, `b19` and `b20`.
        - [ ] The owner decides whether the Chronos repository stays public.
        - [x] CodeProof's repaired log at 1.0.0-rc.14 ([ADR-0077](../05-decisions/0077-codeproof-log-repaired.md)): the four repairs hold, 819 of 820 runs as predicted ([EXP-0121](../06-experiments/EXP-0121-codeproof-log-repaired-campaign.md)), and an [AI review](../06-experiments/ai-review-codeproof-log-repaired.md).
          - [ ] The owner pastes the [report](../06-experiments/codeproof-log-repaired-report.md) to CodeProof: a killed writer's lock stops others when `HOSTNAME` differs, and a checkpoint can sign an entry that is then taken back. A repair gets a new test.
          - [ ] For a next harness of this log: `l10` reads what a decision file holds, `l8` checks that the message about a left entry is true, `l9` has a limit for a takeover that succeeds, host names, several gates with one decision file, and a search for an order that goes back when it is stuck.
        - [x] Eight old ComputeMesh draft pull requests (16, 17, 19, 21, 22, 25, 30, 32) closed without merging, on the owner's word (2027-01-01). Their branches stay, since records here name their commits. 36 stays open.
        - [ ] After AegisQ passes gate P0a and has gateway or vault code: an ADR for it.
  - [x] #17's description points to ADR-0059, EXP-0061 and the rc.9 record, and states the Windows
    concern as open.
  - [ ] A differential campaign against ComputeMesh 1.3.0-rc.4, per the owner's
    review ([ADR-0060](../05-decisions/0060-computemesh-1.3.0-rc.4-differential-campaign.md),
    accepted 2026-12-22 for the model, from branch `proposed/computemesh-1.3.0-rc.4-differential`).
    - [x] F1: the rc.4 pin, its batch reading, `rust/differential/rc4/`, pin tests.
    - [x] F2: services in the rc.4 model; `s3-restart-accounting`; CM13-04 predicted
      to fail it (2 starts, 0 restarts), the after-commit control to keep it.
    - [x] F3: harness, ComputeMesh draft PR #19 (another session).
    - [x] F5/F6 on macOS: 26 runs over 11 scenarios. CM13-04 reproduced 3/3
      (kind 4). Two discrepancies, both kind 2, harness errors (ADR-0060 §6a).
    - [x] F4: E3, `exit-code`, `wait_exit_code` and `not_modelled` (ADR-0060 §6b).
    - [x] E3 compared on rc.4: all 14 batch runs agree on `exit-code` and `wait_exit_code` (harness 15f72af).
    - [ ] Harness follow-up: stall a worker's link, so that
      `cancel-then-worker-kill` can reach the window with an Abort in flight.
    - [ ] Linux runs.
  - [ ] ComputeMesh 1.3.0-rc.5 ([ADR-0061](../05-decisions/0061-computemesh-1.3.0-rc.5-model.md),
    accepted 2026-12-22 for the model, from branch `proposed/computemesh-1.3.0-rc.5-differential`).
    - [x] The rc.5 pin (`7dfe920`), held-dispatch rule, `s3b-restart-bound` with k
      from the trace, `rust/differential/rc5/` (14 scenarios), mutation tests.
    - [x] Predicted: CM13-04 holds under rc.5; a worker lost while a start record
      commits counts a restart outside the bound (candidate kind 4, owner's call).
    - [x] Real rc.5 runs (ComputeMesh draft PR #21, 44 macOS runs): 380 agree,
      9 reproduced, 4 discrepancies (the known rc.4 kind 2 harness error). The
      worker-kill-while-committing s3b violation is reproduced 3/3 (kind 4,
      owner's call). ADR-0061 §8.
    - [ ] Linux runs.
  - [ ] ComputeMesh 1.3.0-rc.6 ([ADR-0056](../05-decisions/0056-computemesh-1.3.0-rc.6-model.md),
    accepted 2026-12-22 for the model, same branch): rc.5 + the CM13-05 fix.
    - [x] The rc.6 pin (`f5f01e2`, frozen as `candidate/1.3.0-rc.6`), `rust/differential/rc6/`,
      predictions: only worker-kill-while-committing changes (restarts 0, s3b
      holds); prediction and mutation tests.
    - [x] Re-pinned to the frozen `f5f01e2` (test-only change since `42901c7`; ADR-0056 §1a).
    - [x] Real rc.6 runs (39 macOS runs, harness tests/differential-rc6 @ a104ecb):
      362 agree, 6 reproduced (h4 orphans), 4 discrepancies (the known kind 2
      `cancel-then-worker-kill` harness error). CM13-05 fixed 3/3. ADR-0056 §9.
    - [ ] Linux runs.
  - [ ] ComputeMesh 1.3.0-rc.7 ([ADR-0057](../05-decisions/0057-computemesh-1.3.0-rc.7-model.md),
    accepted 2026-12-22 for the model, same branch): rc.6 + the CM13-06 fix.
    - [x] The rc.7 pin (`aceac04`, `candidate/1.3.0-rc.7`), `started` on `TaskDone`,
      cluster key `start_fails_until`, `rust/differential/rc7/` (rc.6's 15 files +
      `service-start-fails`, matched to the rc.7 harness: T 85); k excludes an answered
      pre-start failure; prediction and mutation tests.
    - [x] Real rc.7 runs (42 macOS runs, harness tests/differential-rc7 @ 33dfb3f):
      392 agree, 6 reproduced (h4 orphans), 4 discrepancies (the known kind 2
      `cancel-then-worker-kill` harness error). CM13-06 fixed 3/3. ADR-0057 §9.
    - [ ] Owner's call: confirm k excludes answered pre-start failures (§3).
    - [ ] Linux runs.
    - [ ] F3: the rc.4 harness, a separate ComputeMesh draft pull request.
    - [ ] F4: E3 (`exit-code`, `not_modelled`).
    - [ ] F5: the campaign, macOS and Linux. F6: triage.
  - [ ] ComputeMesh 1.3.0-rc.9 ([ADR-0062](../05-decisions/0062-computemesh-1.3.0-rc.9-model.md),
    branch `claude/computemesh-1.3.0-rc.9-campaign`): rc.7's code, new documented bound.
    - [x] The rc.9 pin, `s3c-restart-bound`, `rust/differential/rc9/` (rc.7's 16 files + 3),
      mutation tests, earlier outputs byte-identical.
    - [x] Real rc.9 runs on Linux, ten per scenario
      ([EXP-0063](../06-experiments/EXP-0063-computemesh-1.3.0-rc.9-campaign.md)):
      1,810 agree, 30 reproduced, 20 discrepancies (known kind 2), no real defect.
    - [ ] Independent review of the rc.9 model and harness.
    - [x] Real rc.9 runs on macOS, ten per scenario: identical to Linux (EXP-0063).

## This branch lands on `main` ([ADR-0072](../05-decisions/0072-landing-the-work-branch.md), proposed)

- [ ] Part 1, the envelope: draft [pull request 6](https://github.com/Marioiubas/chronos/pull/6), waiting for the owner.
- [x] The billing is solved, and GitHub's checks pass on part 1 and on this branch. Pull requests 2 and 4 are closed, by the owner's decision (2026-12-26); their branches stay.
- [ ] Parts 2a to 8, in the order of the decision.

## Open owner and course items

- [x] Hosted CI: the payment block is gone since 2026-12-26.
- [ ] Student explain-back: [study plan](../03-java-oop/study-plan.md) items 1–120.
- [ ] Rewrite and rehearse the [presentation draft](../10-presentation/presentation-outline.md),
  including the AI-assistance slide, using the [rehearsal checklist](../10-presentation/rehearsal-checklist.md).
- [ ] Confirm the course's Java/dependency/AI rules before formal submission.
- [ ] Run the laboratory on a real desktop display (only Xvfb has been used so far).
- [ ] Choose an original-code license before public licensing/reuse (2026-12-20: the owner keeps Chronos private and proprietary for now; no licence without further approval).
- [ ] Verify requested Claude model availability in the user's own environment
  (reported in session chat 2026-10-20; model identifiers are not recorded here).

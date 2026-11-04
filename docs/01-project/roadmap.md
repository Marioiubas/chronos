---
title: "Milestone roadmap"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-03
tags: [chronos]
---

# Milestone roadmap

Complete and review each stage before expanding scope. Versions are goals, not dates.

| Version | Deliverable | Exit evidence | State |
|---|---|---|---|
| v0.1 | Headless scheduler, build, tests, vault | Ordering/failure contract tests, repeatable demo | Complete (Java 25, 2026-10-20) |
| v0.2 | Five virtual nodes, messages, topology, fixed then seeded latency | Trace equality, message-routing/drop contracts | Complete: fixed latency (ADR-0006) and seeded jitter/loss (v0.2.1, ADR-0007), [verified](status.md) |
| v0.3 | Fixed-membership Raft elections and heartbeats | Vote/term invariants, split votes, stale timeout tests | Complete (ADR-0008, [EXP-0008](../06-experiments/EXP-0008-raft-elections.md)) |
| v0.4 | Log replication, durable-state model, crashes/recovery, partitions | Safety checks under fault scenarios; no minority commit | Complete (ADR-0009, [EXP-0009](../06-experiments/EXP-0009-raft-replication.md), [EXP-0002](../06-experiments/EXP-0002-majority-partition.md)) |
| v0.5 | Swing/AWT laboratory, inspector, timeline, controls | UI/core separation and headless parity | Complete (ADR-0010, [EXP-0010](../06-experiments/EXP-0010-laboratory.md)); the timeline is the event log plus rewind |
| v1.0 | Repeatable experiment runner, replay, charts, presentation | Revision-bound datasets and reproducible analyses | Complete (ADR-0011, [EXP-0011](../06-experiments/EXP-0011-loss-and-elections.md), [EXP-0012](../06-experiments/EXP-0012-experiment-runner.md), EXP-0002 re-run); presentation materials are drafts for the student |
| v1.1 | PreVote (chosen by the owner after v1.0) | No disruptive rejoin; safety unchanged; the cost measured | Complete (ADR-0012, [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md), [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md)) |
| v1.2 | CheckQuorum (chosen by the owner after v1.1) | A cut-off leader steps down and later commands are rejected; safety unchanged; the cost measured | Complete (ADR-0013, [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md), [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md)) |
| v1.3 | Time-series metrics (chosen with v1.2, to follow it) | Per-tick measurements that tell settling from diverged | Complete (ADR-0014, [EXP-0017](../06-experiments/EXP-0017-stale-leader-time.md), [EXP-0018](../06-experiments/EXP-0018-availability-under-loss.md)) |
| v1.4 | Cluster size and Raft timing in plans (chosen by the owner after v1.3) | Earlier datasets unchanged; PreVote's and CheckQuorum's costs measured across heartbeats and sizes | Complete ([ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md), [EXP-0019](../06-experiments/EXP-0019-timing-and-size.md)) |
| v1.5 | Client retries with deduplication (chosen with v1.4, to follow it) | A command retried after a rejection or a timeout is applied exactly once | Complete ([ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md), [EXP-0020](../06-experiments/EXP-0020-client-retries.md)) |
| v1.6 | Timing beyond the heartbeat ratio: latency in cluster lines (chosen by the owner after v1.5) | Earlier datasets unchanged; the window's length told apart from the ratios of heartbeat and latency to it | Complete ([ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md), [EXP-0021](../06-experiments/EXP-0021-window-and-ratios.md)) |
| v1.7 | Read-only queries with several clients (chosen with v1.6, to follow it) | A linearizable read never returns a value older than a write acknowledged before it began | Complete ([ADR-0018](../05-decisions/0018-read-only-queries.md), [EXP-0022](../06-experiments/EXP-0022-stale-reads.md)) |
| v1.8 | Leadership transfer (chosen by the owner after v1.7, first of four) | A planned handover costs less unavailability than a crash; a transfer to a lost target aborts; safety unchanged | Complete ([ADR-0019](../05-decisions/0019-leadership-transfer.md), [EXP-0023](../06-experiments/EXP-0023-leadership-transfer.md)) |
| v1.9 | Snapshots and log compaction (second of four) | A compacted server and one restored from a snapshot apply the same state; safety unchanged | Complete ([ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md), [EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md)) |
| v1.10 | Membership changes (third of four) | Servers added and removed one at a time without two majorities; safety unchanged | Complete ([ADR-0021](../05-decisions/0021-membership-changes.md), [EXP-0025](../06-experiments/EXP-0025-membership-changes.md)) |
| v1.11 | Client features: follower reads, several requests per client, clients in the laboratory (fourth of four) | Follower reads stay linearizable; requests in flight execute exactly once | Complete ([ADR-0022](../05-decisions/0022-client-features.md), [EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md)) |
| v1.12 | Session expiry, and client scenarios whose faults come at fixed ticks (chosen by the owner after v1.11, first of six) | Every server expires the same sessions at the same index; no request runs in a session without a record; safety unchanged | Complete ([ADR-0023](../05-decisions/0023-session-expiry.md), [EXP-0027](../06-experiments/EXP-0027-session-expiry.md)) |
| v1.13 | Lease-based reads with clocks that drift (second of six) | Inside the drift bound no lease read is stale; beyond it the monitor reports the stale reads; ReadIndex unaffected; safety otherwise unchanged | Complete ([ADR-0024](../05-decisions/0024-lease-reads.md), [EXP-0028](../06-experiments/EXP-0028-lease-reads.md)) |
| v1.14 | Availability under message loss in `available` (third of six) | A `confirmed` series sees message loss; `available` and every committed dataset unchanged | Complete ([ADR-0025](../05-decisions/0025-confirmed-leader-under-loss.md), [EXP-0029](../06-experiments/EXP-0029-confirmed-under-loss.md)) |
| v1.15 | Membership controls in the laboratory (fourth of six) | A change made in the window is recorded and replays to the same trace; replayed on other seeds it applies only where its recipient leads and is refused visibly elsewhere | Complete ([ADR-0026](../05-decisions/0026-lab-membership-controls.md), [EXP-0030](../06-experiments/EXP-0030-lab-membership-replay.md)) |
| v1.16 | One probe round for many reads (fifth of six) | With `batchreads=on` a leader confirms many reads with one probe round and never gives a read a round sent before it arrived; no stale read; off, every fixture and committed dataset unchanged | Complete ([ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md), [EXP-0031](../06-experiments/EXP-0031-one-round-for-many-reads.md)) |
| v1.17 | FIFO client order as an option (sixth of six) | No FIFO client's write runs before an earlier one; a leader holds a write exactly where the same run without FIFO order would reorder; without FIFO order every fixture and committed dataset unchanged | Complete ([ADR-0028](../05-decisions/0028-fifo-client-order.md), [EXP-0032](../06-experiments/EXP-0032-fifo-client-order.md)) |
| v1.18 | Clocks, continued (first of eleven) | Inside the lease bound no stale read under seeded drift on every server's clock; fast followers measured; a lease still counts from its round's start; without drift every fixture and committed dataset unchanged | Complete ([ADR-0029](../05-decisions/0029-clocks-continued.md), [EXP-0033](../06-experiments/EXP-0033-clocks-continued.md)) |
| v1.19 | Sessions, continued (second of eleven) | A registration copy never opens a second session while its first is open; retried keep-alives hold the floor and lose fewer sessions under loss; an LRU bound never exceeded and decided alike on every server; without `retried=on` and `maxsessions=N` every fixture and committed dataset unchanged | Complete ([ADR-0030](../05-decisions/0030-sessions-continued.md), [EXP-0034](../06-experiments/EXP-0034-sessions-continued.md)) |
| v1.20 | Availability with client load (third of eleven) | A `committing` series (the available leader committed a client command of its own term within the minimum election timeout) beside `confirmed`, with stall metrics only where asked for; steady writers as lab scripts; committing and confirmed never above available; without `series committing` every fixture and committed dataset unchanged | Complete ([ADR-0031](../05-decisions/0031-commands-that-commit.md), [EXP-0035](../06-experiments/EXP-0035-commands-that-commit.md)) |
| v1.21 | Membership, continued: catch-up before a change, joint consensus (fourth of eleven) | A `CatchUp` input that replicates to a server as a learner ahead of its change, kept by a later addition; a `JointChange` input through C_old,new (a majority of each half for every decision) and C_new, appended by any leader whose latest configuration is a committed C_old,new; every change and transfer refused while joint or while the leader's own configuration entry is uncommitted; monitor rules for the new transitions; the `add-ahead`, `replace`, and `replace-joint` demos; without the new inputs every fixture and committed dataset unchanged | Complete ([ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md), [EXP-0036](../06-experiments/EXP-0036-catch-up-ahead-and-joint-consensus.md)) |
| v1.22 | Transfers to an automatic target (fifth of eleven) | An `AutoTransfer` input: the leader chooses, once, the member with the highest match index among those it heard from within the minimum election timeout, ties to the first after it, and then runs a named transfer; `AutoTransferRejected` when busy, not leading, or with no member to choose; a monitor rule that every transfer goes to another member; the `handover auto`, `down-target`, and `down-auto` demos; Transfer (auto) in the lab's inspector and `transfer NODE auto`; without the new input every fixture and committed dataset unchanged | Complete ([ADR-0033](../05-decisions/0033-automatic-transfer-target.md), [EXP-0037](../06-experiments/EXP-0037-automatic-transfer-target.md)) |
| v1.23 | Message sizes and chunked snapshots (sixth of eleven) | Message sizes in records (an entry, a snapshot's key, client, or registered session); an opt-in bandwidth on every link, `floor(records / bandwidth)` ticks more, with no draws and no queue; opt-in snapshots in chunks, one in flight per peer, resumed from the follower's `SnapshotReply`, a started transfer keeping its snapshot; a chunk's answer as hearing and, past a learner's high-water mark, as catch-up progress; an opt-in `AppendEntries` anchored at the snapshot for a follower one reply behind; a monitor check that servers at one applied index hold one state; `metrics sizes`; `bandwidth=` and `chunk=` in cluster lines; `catch-up wide=on`; with every option off every fixture and committed dataset unchanged | Complete ([ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md), [EXP-0038](../06-experiments/EXP-0038-message-sizes-and-chunked-snapshots.md)) |
| v1.24 | Per-link latency (seventh of eleven) | Servers in regions (`regions=LETTERS far=TICKS`: one latency within a region, another between two, symmetric, no shape), clients placed with a server; an opt-in `serializable` read mode answered at once by the client's home from its own state, possibly stale; `metrics places` (`far_messages`, `first_leader`); regions in cluster lines, demos, the lab, and scripts; the catalog's `readers-serializable`; with every option off every fixture and committed dataset unchanged | Complete ([ADR-0035](../05-decisions/0035-servers-in-regions.md), [EXP-0039](../06-experiments/EXP-0039-servers-in-regions.md)) |
| v1.25 | Reads ordered after a client's own writes (eighth of eleven) | An opt-in client option (`seen=on`) by which a client keeps the highest log index any answer gave it and sends it with every request (Ongaro §6.4.1); a success names its entry's index; a server holds a serializable read until it has applied that index, and a leader serves a local or lease read below it by ReadIndex; read-your-writes and monotonic reads per client, and with FIFO order the writes issued before an acknowledged one; a monitor rule, `metrics seen`, the `read-back` demo, the lab's `seen=on`; with every option off every fixture and committed dataset unchanged | Implemented and probed; experiment, build audit, and gate in progress ([ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md); [EXP-0040](../06-experiments/EXP-0040-reads-that-follow-what-a-client-has-seen.md) drafted) |
| v1.26 | A graphical time axis in the laboratory (ninth of eleven) | To be set by its ADR | Planned |
| v1.27 | Disk faults (tenth of eleven) | To be set by its ADR | Planned |
| v1.28 | Replayable runs from files (eleventh of eleven) | To be set by its ADR | Planned |

v0.4 was built in that order: replication without faults, then crash recovery,
then partitions. Do not use finite seeded runs to claim consensus correctness for
all executions. v0.5 kept the headless trace as the reference: the window's
runs are scripts that replay to the same trace. For v1.0, experiments must stay
revision-bound and reproducible from recorded inputs.
Membership changes, snapshots/log compaction, and true backward time travel
require separate designs and remained beyond v1.0; linearizable client reads
arrived in v1.7, snapshots in v1.9, membership changes in v1.10, and follower
reads in v1.11.

**After v1.5** the owner chose v1.6 and v1.7 ("lets go for both candidates"),
and both are complete. **After v1.7** the owner chose four milestones in order
("lets do 1 through 4 in order"): v1.8 to v1.11 above, all complete. Each had
its own ADR first and was finished and verified before the next started.
**After v1.11** the owner chose all six candidates, in order ("okay go ahead 1-6
in order"): v1.12 to v1.17 above, each with its own ADR first, each finished and
verified before the next; all six are complete. **After v1.17** the owner
chose all eleven remaining candidates, in order ("okay go ahead with candidates
1-11 in order"): v1.18 to v1.28 above, each with its own ADR first, which sets
its scope, each finished and verified before the next. True backward time
travel is still not planned.

[Raft development gates](../04-distributed-systems/raft-roadmap.md) ·
[Future UI boundary](../02-architecture/package-boundaries.md) ·
[Backlog](../99-claude/backlog.md)

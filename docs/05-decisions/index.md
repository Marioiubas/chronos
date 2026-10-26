---
title: "Architecture decision register"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-24
tags: [chronos]
---

# Architecture decision register

Use consecutive four-digit IDs. Each record preserves context, alternatives,
consequences, and validation. New evidence may supersede a decision with a linked
replacement; do not erase the old rationale.

| ADR | Decision | State |
|---|---|---|
| [0001](0001-deterministic-event-loop.md) | One deterministic event loop and logical time | Accepted |
| [0002](0002-java-gradle-headless.md) | Original external-toolchain selection | Superseded by 0005 |
| [0003](0003-vault-and-ai-memory.md) | Repository-local Markdown vault and concise Claude instructions | Accepted |
| [0004](0004-incremental-scope.md) | Scheduler-only v0.1 and incremental Raft | Accepted |
| [0005](0005-jdk-only-project.md) | JDK-only application, tests, tools, and future Swing/AWT UI | Accepted |
| [0006](0006-virtual-network-model.md) | Fixed-latency virtual network, callback-scoped node contexts, trace schema v1 | Accepted |
| [0007](0007-seeded-variability.md) | SplitMix64 keyed streams, seeded jitter and loss, trace schema v2 | Accepted |
| [0008](0008-timers-and-raft-elections.md) | Node timers, typed observations, crash-stop, Raft elections, trace schema v3 | Accepted |
| [0009](0009-replication-recovery-partitions.md) | Raft log replication, recovery, partitions, client input, trace schema v4 | Accepted |
| [0010](0010-swing-laboratory.md) | Swing/AWT laboratory: headless session and read model, `ui` package rules, replayable `chronos-lab/1` scripts | Accepted |
| [0011](0011-experiment-runner.md) | Experiment plans as data, metrics, revision-bound datasets, Java2D charts, presentation materials | Accepted |
| [0012](0012-prevote.md) | PreVote (opt-in): a pre-candidate role, the voter's lease rule, a term-keeping monitor check, and before/after experiments | Accepted |
| [0013](0013-checkquorum.md) | CheckQuorum (opt-in): a leader steps down without a majority's replies in a window; a one-stretch-per-term monitor check; the `stale-leader` scenario | Accepted |
| [0014](0014-time-series-metrics.md) | Time-series metrics: a per-run timeline from the typed trace (available, leaders, term, applied spread), three time metrics, `series` plan lines, separate CSVs, and line charts | Accepted |
| [0015](0015-cluster-shapes-in-plans.md) | Cluster size and Raft timing in plans: `cluster` lines, scenarios on any size they make sense on, identity columns only when clusters vary, charts per cluster, a timeline summary | Accepted |
| [0016](0016-client-retries-and-deduplication.md) | Client retries with deduplication: a client node on the network, `ClientRequest`/`ClientReply`, request IDs in log entries, per-client sessions in the state machine, three client modes, the `client` demo, optional client metrics | Accepted |
| [0017](0017-latency-in-cluster-lines.md) | Latency in cluster lines: an optional `latency=L` field, all lines or none, a `latency` column only then, and an experiment that separates the window's length from the ratios | Accepted |
| [0018](0018-read-only-queries.md) | Read-only queries with several clients: `ClientQuery`/`QueryReply`, `LOCAL` and `READ_INDEX` reads (Ongaro §6.4) with an echoed probe round, reads mixed into clients' operations, stale-read checks, the `stale-read` demo, optional read metrics | Accepted |
| [0019](0019-leadership-transfer.md) | Leadership transfer (Ongaro §3.10): `TransferLeadership` input, refusals while transferring, `TimeoutNow` once the target is caught up, the target skips PreVote, abort after the minimum timeout, a discipline check, the `handover` demo, optional transfer metrics, a lab action | Accepted |
| [0020](0020-snapshots-and-log-compaction.md) | Snapshots and log compaction (Ongaro ch. 5): an opt-in threshold, a key-value snapshot with the client sessions, `InstallSnapshot` for a peer behind the leader's snapshot, recovery from a snapshot, monitor and timeline rules for compacted logs, optional `snapshot=N` in cluster lines, the `catch-up` demo, optional snapshot metrics | Accepted |
| [0021](0021-membership-changes.md) | Membership changes one server at a time (Ongaro ch. 4): configuration entries used as soon as appended, spares, catch-up rounds for a new server, the 2015 rule (commit an entry of the term first), a leader removing itself, an opt-in vote lease (§4.2.3) with the transfer flag, the membership in snapshots, the `membership` demo, optional membership metrics | Accepted |
| [0022](0022-client-features.md) | Client features (Ongaro §6.3, §6.4): a client policy, several operations in flight with an acknowledged floor in sessions, no FIFO client order (measured), follower reads by a read-index request batched at the follower, the `pipeline` and `readers` demos, optional session and load metrics, clients in the laboratory | Accepted |
| [0023](0023-session-expiry.md) | Session expiry (Ongaro §6.3, Figure 6.1): registered clients with session identifiers from the log, the leader's time in entries, deterministic expiry as entries apply, keep-alives, `SESSION_EXPIRED` and the client's choice to stop or register again, faults at fixed ticks in new client scenarios, the `sessions` demo, optional expiry metrics | Accepted |
| [0024](0024-lease-reads.md) | Lease-based reads (Ongaro §6.4.1, Figure 6.3) and clocks that drift: a clock per node with a rate, timers in the node's own ticks, a clock fault at a fixed tick, an opt-in lease bound that needs the vote lease or PreVote, leases from probe rounds acknowledged by a majority, `reads=lease` with a ReadIndex fallback, no lease once a transfer starts, the log's time never running backwards, the `drift` demo, optional lease metrics | Accepted |
| [0025](0025-confirmed-leader-under-loss.md) | Availability under message loss: a `confirmed` series (the available leader has heard from a majority of its membership, by replies and granted votes delivered in its term, within the minimum election timeout), `unconfirmed_ticks` only in plans that ask for it, `RaftCluster.config()`, every committed dataset unchanged | Accepted |
| [0026](0026-lab-membership-controls.md) | Membership controls in the laboratory: spares in the setup (`spares=N`), `add NODE SERVER` and `remove NODE SERVER` script lines that record the server the change was handed to, Add to cluster and Remove from cluster controls for the current leader, a members row in the inspector, servers outside the membership drawn dashed, and EXP-0030 replaying a recorded script on other seeds | Accepted |
| [0027](0027-one-probe-round-for-many-reads.md) | One probe round for many reads (Ongaro §6.4): an opt-in `batchreads=on`, one round outstanding at the leader, reads served meanwhile waiting for the next round, the read index fixed when a read is served, the outstanding round judged again before a read waits, `-batchreads` names for the readers demos, optional round metrics, and EXP-0031 measuring it against EXP-0026 | Accepted |
| [0028](0028-fifo-client-order.md) | FIFO client order as an option (Ongaro §11.1.2): an exactly-once client's `fifo=on` names, with each write, the write before it while that has no success; a leader holds a write until it has that one, in its log or its state machine, appends the held writes behind it, and refuses them when it steps down or starts a transfer; a FIFO client completes a write only on a success of its current session; a monitor check per incarnation; `metrics fifo`, `pipeline WINDOW fifo=on`, the catalog's `pipeline-W-fifo`, the lab's `fifo=on`; EXP-0032 pre-registered | Accepted |
| [0029](0029-clocks-continued.md) | Clocks, continued: seeded drift on every server's clock (one rate per server drawn before the start from its own stream; clients exact), the drift demo's fault on every follower's clock (`clock=followers`) and scaled to the clock it finds, the lease still counted from its round's start ("from the first reply" is unsafe), the bound stated for every pair of a leader and an echoing follower with a rounding condition, `metrics clocks` (`lease_overlaps`, `clock_spread`, `first_leader_rank`), `drift=D` in plans, demos, and lab scripts; EXP-0033 drafted | Accepted |
| [0030](0030-sessions-continued.md) | Sessions, continued (Ongaro §6.3): a registration's number is its identity, so a copy of a registration opens nothing while the session it opened is open (a copy after that session is gone opens another); with `retried`, a client keeps one number for every attempt of a registration and retries keep-alives like an exactly-once write, their numbers holding the floor through refusals; an opt-in bound on open registered sessions (`maxsessions=N`) that evicts the least recently used by the index of its latest entry; monitor rules for both; `metrics retention`; `maxsessions=N` taken only where clients register; EXP-0034 drafted | Accepted |
| [0031](0031-commands-that-commit.md) | Availability with client load: a `committing` series (the available leader applied a client command of its own term, which it does exactly when it commits it, within the minimum election timeout; no-ops, configuration entries, registrations, and keep-alives do not count), `stalled_ticks` and `longest_stall` only in plans that ask for it, eight writer lab scripts as the load, a timeline fixture, every committed dataset unchanged; EXP-0035 drafted | Accepted |

[ADR template](../90-templates/adr-template.md) · [Architecture](../02-architecture/overview.md)

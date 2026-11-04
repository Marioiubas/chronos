---
title: "ADR-0024 — Lease-based reads and clocks that drift (v1.13)"
type: adr
status: accepted
created: 2026-10-23
updated: 2026-11-03
tags: [chronos]
---

# ADR-0024 — Lease-based reads and clocks that drift (v1.13)

## Context

The second of the six milestones the owner chose after v1.11 ("okay go ahead
1-6 in order"): lease-based reads, with clocks that drift so that the lease's
assumption can fail.

Since v1.7 a leader answers a linearizable query only after a round of
heartbeats confirms that a majority still follows it (ReadIndex,
[ADR-0018](0018-read-only-queries.md)). Every node reads one clock, the
simulation's tick, so no clock can run fast or slow. v1.12 stamped entries
with that one clock and said that v1.13 would bring clocks that drift
([ADR-0023](0023-session-expiry.md)).

Ongaro's dissertation (the copy read for ADR-0016, PDF SHA-256 `c9b8a814…`):
- §6.4.1, p. 74: "To use clocks instead of messages for read-only queries,
  the normal heartbeat mechanism would provide a form of lease. Once the
  leader's heartbeats were acknowledged by a majority of the cluster, the
  leader would assume that no other server will become leader for about an
  election timeout, and it could extend its lease accordingly (see Figure
  6.3). The leader would then reply to read-only queries during that period
  without any additional communication. (The leadership transfer mechanism
  presented in Chapter 3 allows the leader to be replaced early; a leader
  would need to expire its lease before transferring leadership.)"
- Figure 6.3, p. 74: once the heartbeats are acknowledged by a majority, the
  leader "would extends [sic] its lease to start + election timeout / clock
  drift bound, since the followers shouldn't time out before then."
- §6.4.1, p. 74: "The lease approach assumes a bound on clock drift across
  servers (over a given time period, no server's clock increases more than
  this bound times any other). Discovering and maintaining this bound might
  present operational challenges (e.g., due to scheduling and garbage
  collection pauses, virtual machine migrations, or clock rate adjustments
  for time synchronization). If the assumptions are violated, the system
  could return arbitrarily stale information." LogCabin does not implement
  it, and the dissertation does not recommend it "unless necessary to meet
  performance requirements".
- §4.2.3 (the vote lease of [ADR-0021](0021-membership-changes.md)): a
  server that hears from a leader within the minimum election timeout
  neither adopts a candidate's term nor grants its vote.
- §9 lists, among open questions, "How well does leader election work when
  servers experience severe clock drift?"

The etcd Raft library (`raft.go` at v3.6.0, the copy read for ADR-0013)
offers `ReadOnlyLeaseBased`, which "can be affected by clock drift", and
refuses it unless CheckQuorum is on: there, CheckQuorum also turns on the
rule that ignores votes "within the minimum election timeout of hearing from
a current leader". Here that rule is the vote lease, and PreVote's lease
rule for pre-votes ([ADR-0012](0012-prevote.md)).

LogCabin's `ClusterClock` (`Server/RaftConsensus.h`) keeps the time it
stamps on entries for session expiry monotone: "Cluster times in committed
log entries monotonically increase, so the state machine will see cluster
times monotonically increase." Its snapshots keep the last entry's cluster
time.

## Decision

### Clocks per node (network)

1. **Every node reads its own clock.** A clock has a rate in parts per
   thousand of true time, 1000 by default. Its reading is its reading at the
   last change of rate, plus the true ticks since then times the rate,
   divided by 1000 and rounded down. `NodeContext.now()` returns the node's
   own reading, and a timer of `d` ticks fires at the first true tick at
   which the node's reading has advanced by `d`. The trace keeps true time.
   - With every rate at 1000 a reading is true time, so every earlier run,
     fixture, and dataset is unchanged.
2. **A clock fault.** `scheduleClockRate(time, node, rate)` sets a node's rate
   from a tick on, from 1 to 4000 parts per thousand, and is recorded as a
   fault, `ClockChanged(time, node, rate)`, like a crash or a partition. A
   pending timer keeps the reading it is due at and is re-timed. A clock
   belongs to the machine: a crash and a recovery keep its rate. This stands
   for §6.4.1's causes: rate adjustments, migrations, and pauses of the
   clock (a pause of the whole process is a crash).

### Lease-based reads (§6.4.1, Figure 6.3)

3. **Opt-in `RaftConfig.leaseBound`,** the assumed clock-drift bound in parts
   per thousand, at least 1000 (1100: no server's clock runs more than 1.1
   times as fast as another's); 0 means no lease. It requires the vote lease
   or PreVote, and `RaftConfig` rejects it otherwise: without a rule that
   keeps servers that hear from a leader from electing another, a lease is
   unsafe even with exact clocks (etcd makes the same demand). CheckQuorum is
   not needed: it bounds how long a cut-off leader keeps leading, not when
   another can be elected.
   - **Corrected in v1.18:** PreVote's rule covers pre-votes only. A follower
     could grant a pre-vote, then accept the leader's round and echo it, and
     then grant the pre-candidate's `RequestVote`: the pre-votes met the
     majority that echoed only in that follower, and its promise began after
     its pre-vote. With a lease bound, every server now refuses a
     `RequestVote` while it hears from a leader, as under the vote lease,
     whatever the vote rule; a leader hears from itself, so it refuses too and
     keeps its term. etcd's in-lease check (`Step`, in the copy read for
     ADR-0013) covers `MsgVote` and `MsgPreVote` alike. Found by the v1.18
     plan audit: with exact clocks and PreVote alone, a scripted schedule
     gave a stale lease read (`RaftClusterTest`). The configuration still
     requires a vote rule.
4. **The lease's length,** in the leader's ticks: the minimum election timeout
   times 1000 divided by the bound, rounded down (Figure 6.3).
5. **Rounds start the lease.** With a lease bound, every time a leader sends
   AppendEntries to all its peers (a heartbeat or replication) it starts a
   new probe round, numbered as in ADR-0018, and notes its own reading. A
   reply in its term echoes the round. The lease lasts from the start of the
   latest round echoed by a majority (the leader counts with its newest
   round) for the lease's length.
6. **`ReadMode.LEASE` (`reads=lease`).** A leader that holds a lease and has
   committed an entry of its term answers at once from its state machine. A
   leader without one serves the query as a `READ_INDEX` query. The reply
   says which, `lease=true` printed only when set, and the client's
   observation of the answer carries it. A follower refuses with its hint, as
   for `READ_INDEX`; without a lease bound every `LEASE` query is served as a
   `READ_INDEX` one.
7. **Transfers end the lease.** A leader that starts a transfer holds no lease
   for the rest of its term, because the target's election is exempt from the
   vote lease (§6.4.1's parenthesis). A leader that steps down, crashes, or
   recovers holds none either: a lease is volatile.
   - **Corrected in v1.18:** a follower's promise was volatile too. A
     follower that echoed a round, crashed, and recovered while the lease
     held had no leader contact, and granted votes at once. With a lease
     bound, a server that recovers now counts its restart as contact: it
     grants no vote or pre-vote for a minimum election timeout of its own
     ticks, no longer than it already waits before it can stand. Found by
     the v1.18 plan audit: with exact clocks and the vote lease, a scripted
     schedule gave a stale lease read (`RaftClusterTest`). No packaged
     fixture changed with either correction.

### The log's time with clocks that drift

8. **The log's time never runs backwards.** A leader stamps an entry with the
   later of its own reading and the time of the entry before it, or of its
   snapshot's last entry, which `Snapshot` now keeps. LogCabin guarantees
   the same. With exact clocks a leader's reading is never behind, so v1.12's
   stamps are unchanged.

### Checks and measurements

9. **The monitor** checks a `LEASE` read like a `READ_INDEX` read: a stale one
   is a violation, whatever made it stale. A clock fault beyond the bound is
   reported in the trace beside it.
10. **`metrics lease`:** `lease_reads` (answered under a lease) and
    `lease_fallbacks` (`LEASE` queries served by ReadIndex).

### The demo

11. **`drift lease|read-index RATE`** (`lease=B` sets the bound, 1100 by
    default; the vote lease is turned on unless PreVote or the vote lease
    is):
    - five servers; a writer and a reader numbered after them, both
      exactly-once;
    - the writer is handed `x=1` at t=50, `x=2` at t=90, and `x=3` at t=150;
      the reader `?x` at t=55, every ten ticks from t=85 to t=195, and at
      t=215 and t=235, read by ReadIndex or under a lease;
    - at t=80 the server leading then (n1 if none leads) is cut off with the
      reader, and its clock runs at RATE parts per thousand from then on; the
      cut heals at t=200; the run ends at t=300.

    Only the fault's target depends on the run (the server leading at that
    tick); every fault and every input comes at a fixed tick (ADR-0023, item
    13).
    - *Clarified during the code:* the demo is named for the clock and takes
      the read mode and the rate, not `lease-read exact|slow`, so that one
      demo covers every arm of the experiment: a rate inside the bound, rates
      beyond it, and ReadIndex beside lease reads at each.
12. **The catalog** has `drift-MODE-RATE` for both modes and the rates 1000,
    950, 500, 250, and 100, in the six configurations with PreVote or the
    vote lease: a lease needs one, and adding the vote lease to the other two
    would repeat the vote lease's own runs under other names. The command
    line takes `lease=B` for the Raft demos and the laboratory.
    - *Clarified during the code:* cluster lines do not take `lease=B`: no
      scenario other than the drift demo reads under a lease, and its bound
      stays fixed in the experiment.

### The laboratory

13. The header and the command line take `lease=B`, clients `reads=lease`, and
    a script line `clock NODE RATE` sets a clock's rate. A Clock control sets
    the selected server's rate. The inspector shows a node's clock (reading
    and rate) and a leader's lease.

### The experiment

14. **EXP-0028, pre-registered:** the slow rate (none, inside the bound,
    beyond it) against `read-index` and `lease`, without and with jitter and
    loss, on held-out seeds.

## Alternatives

- **Seeded drift for every clock** (each rate drawn around 1000). Realistic,
  but a fast clock times out first and tends to lead, and a fast leader's
  lease ends early: the leaders that break the assumption would be rare and
  the effect blurred. A fault at a fixed tick shows the assumption failing
  directly. It can come later on top of item 1. (Built in
  [ADR-0029](0029-clocks-continued.md), for servers.)
- **etcd's lease:** no explicit start; a leader serves lease reads until
  CheckQuorum would step it down. Simpler, but the lease then depends on the
  step-down timer, and Figure 6.3 describes an explicit start.
- **A lease without a vote rule.** Unsafe even with exact clocks: a server
  that did not hear from the leader can win the votes of servers that did, at
  once. Rejected by the configuration, as etcd rejects it.
- **LogCabin's cluster clock** (time continues from the last entry's time at
  the leader's rate). It would change every v1.12 stamp, golden master, and
  dataset; the later-of rule keeps them and the same monotone guarantee.
- **Leases at followers.** A follower has no lease of its own; follower reads
  stay ReadIndex reads (ADR-0022).
- **Waiting out the lease before a transfer.** Safe, but it delays every
  transfer by up to an election timeout; giving the lease up is as safe.
- **A clock that stops (rate 0).** A stopped clock with a running process is a
  narrow case; a stopped process is a crash.

## Consequences

- `network`: per-node clocks, `NodeContext.now()` as the node's reading,
  timers in the node's ticks, `scheduleClockRate`, and the `ClockChanged`
  fault.
- `consensus`: `RaftConfig.leaseBound`, `ReadMode.LEASE`, the leader's rounds
  and lease, the reply's lease flag, the later-of stamp, and `Snapshot`'s
  time.
- `experiment`: a `LEASE` metric group.
- `app`, `visualization`, `ui`: the demo, `lease=B`, `clock NODE RATE`, the
  Clock control, and the inspector's clock and lease rows.
- **Limits:**
  - one fault per run in the demo, on the leader at a fixed tick;
  - clock rates are constant between faults; no jitter in a clock;
  - the lease starts at the round's start, not at the first reply, which is
    safe but shorter than it could be (Corrected by
    [ADR-0029](0029-clocks-continued.md): the round's start is the latest
    safe start under a clock-drift bound alone.);
  - the lease's promise rests on the voters' rule (item 3) and on a
    recovered server's wait (item 7, both corrected in v1.18); the model has
    no durable record of when a server last heard from a leader;
  - message latency is in true ticks, unaffected by clocks.

## Validation

- **Network:** readings and timers under rates and changes of rate; a timer
  pending across a change; exact clocks unchanged.
- **Server:** the lease's start and length, extension by rounds, the fallback
  to ReadIndex, the end of the lease on a transfer, a step-down, and a
  recovery; the later-of stamp across a leader change and a snapshot.
- **Cluster (added in v1.18):** a pre-vote granted before an echo becomes no
  vote after it, under PreVote alone; a follower that crashes and recovers
  while a lease holds refuses the vote, under the vote lease. Each schedule
  gave a stale lease read before the correction.
- **Monitor:** a hand-built trace of a stale lease read.
- **Demo:** golden masters checked by hand for `exact` and `slow`.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0018](0018-read-only-queries.md) (read modes, probe rounds),
[ADR-0021](0021-membership-changes.md) (the vote lease),
[ADR-0012](0012-prevote.md) (PreVote's lease rule), and
[ADR-0023](0023-session-expiry.md) (the log's time). Sources: Ongaro 2014,
§6.4.1 and Figure 6.3 (p. 74), §4.2.3; etcd `raft.go` v3.6.0; LogCabin
`Server/RaftConsensus.h`.

Later (2026-11-03): for a client that tracks the highest index it has seen
([ADR-0036](0036-reads-that-follow-what-a-client-has-seen.md)), a leader under
its lease that has applied less than that index serves a `lease` query by
ReadIndex instead of answering it at once. Within the bound this never happens;
beyond it, the client is not shown a state older than one it has seen, though
the read can still miss other clients' writes.

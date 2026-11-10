---
title: "Distributed-system and failure model"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-11-10
tags: [chronos]
---

# Distributed-system and failure model

This is the target model for v0.2 onward. **Implemented in v0.2:** fixed membership,
one process, delivery only by scheduled messages, static directed links with fixed
latency, and sends on missing links recorded as drops
([ADR-0006](../05-decisions/0006-virtual-network-model.md)). **Implemented in v0.2.1:**
seeded per-link loss and jitter; jitter can reorder messages on a link
([ADR-0007](../05-decisions/0007-seeded-variability.md)). **Implemented in v0.3:**
crash-stop as scheduled scenario control. A crashed node never acts again, and
later deliveries to it are dropped. Its in-flight sends still arrive
([ADR-0008](../05-decisions/0008-timers-and-raft-elections.md)). **Implemented in
v0.4** ([ADR-0009](../05-decisions/0009-replication-recovery-partitions.md)):
- **Recovery.** A recovered node keeps the fields its behavior documents as
  durable (for Raft: term, vote, log) and resets the volatile ones. Without a
  disk, durable writes are instantaneous and atomic. Since v1.27
  ([ADR-0038](../05-decisions/0038-disks-and-lost-writes.md)) a Raft server may
  have a disk: each durable change is a write that becomes stable only at a
  sync, a fixed delay of the server's own ticks after its first unsynced write,
  and a recovered server keeps what was synced, plus, with torn writes, a prefix
  of the rest drawn from its disk stream; it observes `DiskRestored`.
- **Partitions.** A partition splits the nodes into two sides that cannot reach
  each other in either direction, until a heal. Whether a message arrives is
  decided at its delivery time, so a message in flight across a new cut is
  dropped as `partitioned`.
- **Client input.** Scenarios hand commands to nodes as input, which does not
  cross links.
- **Clients on the network (v1.5, ADR-0016).** A `RaftClient` runs on its own
  node and talks to the servers by messages, so its requests and the answers can
  be lost, delayed, partitioned, or sent to a crashed server. Clients are not
  members: they never vote and do not count for majorities. They do not crash
  in the scenarios, and keep nothing on disk.
- **Reads (v1.7, ADR-0018).** A client's read is answered by a leader from its
  applied state, never through the log. Consistency is judged against
  acknowledged writes: a read is stale when it misses a write whose client heard
  it completed before the read began. Until v1.13 every node shared one
  logical clock; since then each has its own (below).
- **Leadership transfer (v1.8, ADR-0019).** An operator, modeled as scenario or
  lab input, may ask a leader to hand over to a named server. `TimeoutNow` has
  the same effect as the target's election timer firing, so it needs no new
  safety argument: any server may time out early. Voters have no rule against
  real votes while they hear from a leader (§4.2.3 is not modeled), so a
  transfer's election needs no permission flag. Since v1.10 the vote lease is
  modeled as an option, and a transfer's election carries the flag.
- **Snapshots (v1.9, ADR-0020).** A snapshot is durable like the log, and
  covers only applied entries, so it holds only committed state. Messages have
  no sizes: an `InstallSnapshot` is one message, like a heartbeat, and the
  model cannot show the cost of sending a large state. Every event is
  instantaneous, so taking a snapshot never blocks anything.
- **Membership changes (v1.10, ADR-0021).** Servers are added and removed one
  at a time, through configuration entries in the log; each server uses the
  latest membership in its log, committed or not. The set of servers is fixed
  when a cluster is built: spares exist from the start, outside the membership,
  and a removed server keeps running. Clients know every server. Any majority
  of an old membership overlaps any majority of the next one; with Ongaro's
  2015 rule (a leader commits an entry of its term before appending a
  configuration), this keeps one leader per term. The vote lease (§4.2.3) is
  opt-in.
- **Client features (v1.11, ADR-0022).** A client may keep several operations
  in flight. Raft gives them no FIFO order (§11.1.2): jitter and retries may
  execute a client's writes in another order than it issued them, and the
  model measures this instead of preventing it. A session forgets numbers
  below the client's acknowledged floor, which is safe because a number below
  the floor had a success reply, sent only after it was applied (or, for a
  keep-alive, a refusal from the server it went to, which appended nothing;
  corrected before v1.19: before, a write could raise the floor past a
  keep-alive still on its way). A follower
  may answer a read from its own state once it has applied a read index the
  leader confirmed with a majority after the read arrived (§6.4).
- **Session expiry (v1.12, ADR-0023).** A client may register; its session is
  named by the index of its registration entry. With a session timeout, a
  leader stamps each entry with its tick, and every server expires idle
  registered sessions as it applies entries, by the entry's time, so all
  servers expire the same sessions at the same index (§6.3). The log's time
  moves only when something is appended. A request in a session with no record
  does not run. Implicit sessions, of clients that never register, never
  expire.
- **Sessions, continued (v1.19, ADR-0030).** A registration's number is its
  identity: a copy whose client and number match an open session's opens
  nothing, so a client that keeps its number (`retried`) has at most one
  session per registration open at a time. Once that session is gone a later
  copy opens another, which its client may never use. With `retried`,
  keep-alives are retried, and their numbers hold the floor until a success.
  An optional bound evicts the least recently used session by the index of
  its latest entry: the same on every server, and without a clock. The log's
  time runs at the stamping leader's rate, while clients keep exact clocks:
  a fast leader ages sessions faster, and a leader change can make the log's
  time jump or stand still. A session kept alive every K ticks and retried
  after R survives k lost attempts in a row about while
  (K + k·(R + 2λ))·ρ/1000 ≤ T, for the leader's rate ρ, latency λ (since
  v1.24, the latency between the client and the leader, far when they sit in
  different regions), and timeout T: an estimate, not a guarantee.
- **Clocks and leases (v1.13, ADR-0024).** Each node reads its own clock, which
  runs at a rate in parts per thousand of true time, 1000 unless a clock fault
  changes it; timers count the node's own ticks. A rate is constant between
  faults, has no jitter, and survives a crash. Message latency is in true
  ticks. The trace keeps true time, so the monitor judges reads by when they
  really happened. A lease assumes the drift bound (§6.4.1): the model lets a
  scenario break it on purpose, and a lease read that is stale is a violation
  like any other. Leaders stamp entries with the later of their reading and
  the previous entry's time, so the log's time never runs backwards.
- **Seeded drift and the bound for every pair (v1.18, ADR-0029).** With a drift
  D in the conditions, each server's clock runs at a rate drawn once, before
  the start, from 1000 − D to 1000 + D, and keeps it unless a fault changes
  it; clients keep exact clocks, because the monitor dates a read's start by
  its client's reading. A lease's promise (no other server leads while it
  holds) rests on two voters' rules, since the correction of ADR-0024 in
  v1.18: with a lease bound every server refuses a `RequestVote` while it
  hears from a leader, whatever the vote rule, and a server that recovers
  counts its restart as leader contact. It then needs, for every follower
  whose echo counted, that its clock runs at most B/1000 times as fast as the
  leader's over the lease, so a fast follower breaks it as a slow leader
  does, and at least 500/λ per thousand (λ the shortest link latency, 250 in
  the demos), because a follower's reading is rounded down and its promise
  can end one of its own ticks early. Seeded drift keeps both when
  D ≤ 1000 (B − 1000) / (B + 1000): 47 for B = 1100. The lease still starts at
  its round's start: any later start would trust a bound on message delay.
- **Availability under loss (v1.14, ADR-0025).** Measurement only: a
  timeline's `confirmed` series counts a leader as confirmed when replies and
  granted votes from a majority reached it within the minimum election
  timeout. It reads deliveries from the trace; the protocol is unchanged.
- **Availability with client load (v1.20, ADR-0031).** Measurement only: a
  timeline's `committing` series counts a leader as committing when it
  applied a client command of its own term within the minimum election
  timeout. A leader applies an entry of its term exactly when it commits it
  (the commit rule of v0.4: only an entry of the current term stored on a
  majority, and apply at once), so the series reads commits from the
  trace's applies. A commit implies a recent majority of replies only when
  the entry was appended within the window and the membership has not
  changed since. The load comes from lab scripts, through the unchanged
  client; the protocol is unchanged.
- **Joint configurations and learners (v1.21, ADR-0032).** A configuration
  may be joint, C_old,new: its members are both halves, and every majority
  (votes, pre-votes, commitment, CheckQuorum, ReadIndex confirmations, the
  lease) is a majority of each half (§4.3). A joint change catches its new
  servers up, appends C_old,new, and once that has committed with an entry of
  the leader's term, C_new; any leader whose latest configuration is a
  committed C_old,new appends C_new. Configurations in use together are
  equal, consecutive, or siblings of one committed configuration, so their
  majorities meet (an argument, not a proof; see
  [Raft invariants](raft-invariants.md)). A learner is a server a leader
  replicates to that is in no configuration: the servers a change catches up,
  and since v1.21 a server caught up ahead of its change (`CatchUp`), which
  lives as long as the leader's leadership. A learner counts in no majority.
  Removed servers are not shut down by the protocol; the replace demos stop
  them on purpose (§4.1).
- **What a leader knows of a member's liveness (v1.22, ADR-0033).** Only
  when it last received an `AppendReply` of its own term from it (a refusal
  counts), in its own clock. An automatic transfer counts a member as
  available when that was within the minimum election timeout, or, for a
  member not heard from yet in this leadership, when the leader was elected
  within it. A server that fails just after its latest reply looks available
  for up to a window, and in a leadership's first round trip every member
  does; a live member whose replies were all lost for a window looks gone.
  It is a heuristic for choosing a target, never a safety rule: a transfer is
  safe whoever is chosen.
- **Message sizes and a bandwidth (v1.23, ADR-0034).** A message carries
  records of replicated state: an `AppendEntries` one per entry, an
  `InstallSnapshot` one per key, client, and registered session of its snapshot
  (or chunk), every other message none. With an optional bandwidth `B`, the
  same on every link, a message of `p` records arrives `floor(p / B)` ticks
  after its latency and jitter alone would bring it. No draw is made, so the
  seeded streams are unchanged. Links are not queues: each message starts
  crossing when it is sent, so a small message can overtake a large one sent
  before it on the same link, as jitter already allows, and a large message
  never delays a heartbeat sent after it (head-of-line blocking is not
  modeled). Sizes are records, not bytes; a header costs nothing.
- **Servers in regions (v1.24, ADR-0035).** Optionally, each server sits in a
  region named by a letter: two servers in one region are the near latency
  apart, two in different regions the far latency, in both directions, fixed
  for the run. Regions have no shape (every two are equally far apart), and the
  far latency is at least the near one, so latencies obey the triangle
  inequality and no detour through a third node is shorter than a link. Client
  `i` sits with server `((i − 1) mod servers) + 1`. Each link keeps its own
  seeded stream and draw order, so a placed run loses the same messages as one
  without regions and delivers each later by its link's extra latency. Timing
  is stated, not enforced (§3.9): a far majority lengthens a leader's rounds,
  and timers keep their configured lengths.
- **Serializable reads (v1.24, ADR-0035).** A `serializable` read is answered
  at once by the client's home server from its own state machine, in any role,
  with the index it has applied. The value is the log's at that index (State
  Machine Safety), but the read may miss a write acknowledged before it began,
  and a client that retries at another server may see an older state, unless
  the client tracks what it has seen (v1.25, below).
- **What a client may observe (v1.25, ADR-0036).** Opt-in per client
  (`seen=on`, Ongaro §6.4.1): the client keeps the highest log index any answer
  gave it and sends it with every query, write, and keep-alive; a success to a
  request that carried it names its entry's index. A server that has applied
  less holds a serializable read until it has (no server timer; a crash loses
  it), and a leader serves a local or lease read below it by ReadIndex. So a
  tracking client never reads a state older than one it has read, nor older
  than one that contains its acknowledged writes: read-your-writes and
  monotonic reads, per client, from one index. A write follows the client's
  reads without a mechanism: the copy that runs is appended above everything
  committed. Nothing is promised about other clients' writes (no causal order
  across clients) or about the client's writes still in flight; the guarantee
  is about states (indexes), not values, since an earlier write that runs again
  later can overwrite a later one.
- **Membership changes from the laboratory (v1.15, ADR-0026).** The same
  `AddServer` and `RemoveServer` inputs as scenarios, handed to a named
  server at a tick; nothing in the model changed.
- **Read rounds shared (v1.16, ADR-0027).** With `batchreads=on` a leader
  keeps one probe round outstanding; reads it serves meanwhile wait and share
  the next round. A round still starts only after its reads were served, and
  only a reply in the term of the request it answers echoes a round (v1.14),
  so step 3 of §6.4 holds for every read. The guarantee rests on the order of
  events, not on any latency: no read is given a round that was sent before
  it arrived.
- **FIFO client order (v1.17, ADR-0028).** Opt-in per exactly-once client
  (§11.1.2). Its writes name the write before them while that has no success,
  and a leader holds a write until it has that one, in its log or its state
  machine; the held writes are volatile and refused on a step-down or a
  transfer. Then a client's first executions follow the order it issued its
  writes. Across a session expiry a write that ran in the old session without
  its success reaching the client runs again in the new one. Reads are not
  ordered with writes, unless the client also tracks what it has seen (v1.25,
  ADR-0036): then a read that follows an acknowledged write follows every write
  the client issued before that one too. Without the option, ADR-0022's model
  stands.

**Since v1.6** an experiment can set the fixed latency of every link per
cluster ([ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md)).
EXP-0021 found that results under loss follow the ratios of heartbeat and
latency to the election timeout, not the tick unit.

A finite fixed-membership cluster executes inside a single process. Logical nodes
communicate only by scheduled message delivery. Transport can eventually delay,
drop, reorder, and partition directed links. Delivery order is an explicit scenario
outcome, not an operating-system race. Byzantine/corrupt-message behavior is excluded.

A crashed node stops processing. Recovery restores modeled durable term/vote/log
state but resets explicitly defined volatile state. Persistent storage modeling must
precede recovery claims. Since v1.27 (ADR-0038) a disk's flush latency and what a
crash loses of unsynced writes are modeled (a power loss is every server crashing
at one tick); real process crashes, corruption, latent sector errors, and a disk
that loses data it synced long ago are not.

Safety and liveness need different evidence. Arbitrary delay/partition cannot justify
a promise of eventual leader election. Liveness experiments must state eventual
connectivity, bounded-delay/timing assumptions, and an available majority. Timing
parameters affect availability; safety should not depend on a perfectly accurate
failure detector.

A minority partition may retain a node that believes it is leader. Therefore “only
one leader in the entire cluster at every time” is not a correct invariant. Raft's
election safety is at most one elected leader **per term** under its protocol/model.
Different terms can coexist across a partition while commitment remains majority-gated.

See [Raft invariants](raft-invariants.md), [development gates](raft-roadmap.md), and
[primary Raft source](../08-research/sources.md). Fixed membership was the first scope;
single-server membership changes arrived in v1.10, and joint consensus in v1.21.
Byzantine consensus remains deferred.

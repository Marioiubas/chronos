---
title: "ADR-0027 — One probe round for many reads (v1.16)"
type: adr
status: accepted
created: 2026-10-24
updated: 2026-10-28
tags: [chronos]
---

# ADR-0027 — One probe round for many reads (v1.16)

## Context

The fifth of the six milestones the owner chose after v1.11 ("okay go ahead
1-6 in order"): one probe round for many reads, measured before and after.

Since v1.7 a leader confirms its leadership for each `READ_INDEX` query with a
probe round of its own: a heartbeat to every peer, whose echo by a majority
answers the query ([ADR-0018](0018-read-only-queries.md), item 4). Since v1.11 it
does the same for each follower's read-index request, while the follower batches
the queries that arrive during its request into its next one
([ADR-0022](0022-client-features.md), item 7). Only the reads that wait for a
leader's first commit in its term already share a round: the leader serves them
together when that commit comes.

[EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md) measured
the cost: "The leader runs a probe round for each query: 36 rounds, against
18–24 requests and direct queries in `follower` mode." At jitter 0 the busiest
server handled 986.50 messages on average in `read-index` mode, against 569.14
in `follower` mode. Its limits say: "A leader that batched them would make
`read-index` mode lighter than measured here."

Ongaro's dissertation (the copy read for ADR-0016, PDF SHA-256 `c9b8a814…`):
- §6.4, p. 73, step 3: the leader "issues a new round of heartbeats and waits
  for their acknowledgments from a majority of the cluster. Once these
  acknowledgments are received, the leader knows that there could not have
  existed a leader for a greater term at the moment it sent the heartbeats."
- §6.4, p. 73: "To improve efficiency further, the leader can amortize the cost
  of confirming its leadership: it can use a single round of heartbeats for any
  number of read-only queries that it has accumulated."
- §6.4, p. 73: "LogCabin implements the above algorithm on leaders, and it
  amortizes the cost of the heartbeats across multiple read-only queries under
  high load."
- §6.4.1, p. 74: confirming leadership by messages "requires a round of
  heartbeats to half the cluster for each batch of read-only queries, which adds
  latency to the queries."

Step 3's guarantee is about the moment the heartbeats were sent. A round says
nothing about a read that arrived after it was sent.

## Decision

### Batching

1. **Opt-in `RaftConfig.batchReads`** (`batchreads=on`), off by default. Off,
   nothing changes: every earlier run, fixture, and dataset is as it was.
2. **One round outstanding.** With batching, a read the leader serves while
   reads wait for a round's echoes does not start a round of its own: it waits
   for the next round. When the outstanding round is confirmed and its reads are
   answered, the leader starts one round for every read that waited, and sends
   it to every peer at once. A read served while no round is outstanding starts
   one at once, as before.
   - A read here is a `READ_INDEX` query, a `FOLLOWER` query the leader serves
     itself, a `LEASE` query it serves without a lease (ADR-0024, item 6), and a
     follower's read-index request.
   - Before a read waits, the leader judges the outstanding round again against
     its current membership. A membership that shrank since the round's last
     echo, to the leader alone at the extreme, may already confirm it, and no
     echo would come to say so. Then its reads are answered and the new read
     starts its own round, as without batching.
   - This is the follower's rule (ADR-0022, item 7), at the leader.
3. **A round starts after its reads were served.** A read gets a round number
   only when its round starts, never the number of a round already sent: an echo
   of the outstanding round may answer a heartbeat sent before the read arrived.
   Reads that arrive in the same tick as a round, after it went out, wait for the
   next one. The order of events decides, not the tick.
4. **The read index is fixed when the read is served** (step 2, read by read): at
   its arrival, or at the leader's first commit in its term if it waited for that
   (step 1). A read that waits for the next round keeps its index. The leader
   still answers from its state when it answers; a follower's grant carries the
   index fixed when its request was served.
5. **Everything else is ADR-0018's**, item 4 as corrected in v1.14: only a reply in
   the term of the request it answers echoes a round. An echo of a round confirms
   every read of that round or earlier; a majority of the membership, the leader
   counted if a member, answers it; while reads wait, every `AppendEntries`
   carries the latest round, so later heartbeats confirm a round whose first
   echoes were lost; a leader that steps down refuses every waiting read, those
   waiting for a round included; a crash loses them.
6. **Leases and transfers.** A `LEASE` query served under a lease is answered at
   once, even while a round is outstanding. A fallback that waited stays a
   ReadIndex read when its round starts, even if a lease began meanwhile. Every
   broadcast still starts a lease round (ADR-0024, item 5), the batch's too. A
   transferring leader refuses new reads, as before, and keeps serving the reads
   it accepted: a batch that waited still gets its round.

### Measurements, demos, and the laboratory

7. **`metrics rounds`:** `probe_rounds`, the distinct (leader, term, round) among
   the `AppendEntries` handed to the network with a round. With a lease bound
   every broadcast starts a round of its own and its messages carry that number,
   so a ReadIndex round's own number never goes out: the metric then counts
   broadcasts, not read rounds.
8. **No new demo.** The Raft demos take `batchreads=on`. The catalog has
   `readers-read-index` and `readers-follower` with `-batchreads`, in the eight
   configurations. `-batchreads` comes last, after the configuration's other
   suffixes, because it is a configuration flag like `-leaseB`. A trace header's
   name ends in `-batchreads` only when it is on.
9. **The laboratory:** the header and the command line take `batchreads=on`,
   printed only when set.

### The experiment

10. **EXP-0031, pre-registered:** the readers demo in both modes, without and
    with batching, under EXP-0026's three conditions, on held-out seeds 101–200;
    the arms without batching must reproduce EXP-0026's rows.
    - No experiment here can expose an unsafe join (a read given the outstanding
      round's number). A stale answer would need a server's echo of that round
      to stay in the network while the server votes for a new leader, that
      leader commits a write, and the write's client hears of it before the read
      reaches the old leader: at least five latencies in transit, where no
      plan's network delays a message by more than latency plus jitter. The
      stale-read demo's cut-off leader confirms no round at all. The evidence
      for item 3 is a unit test that the unsafe-join mutant fails.
    - Later (2026-10-28): with servers in regions
      ([ADR-0035](0035-servers-in-regions.md)) one far message can outlast five
      near ones, so a plan's network can now delay a message by more than the
      near latency plus jitter. The join stays safe (a read waits for the next
      round), and its evidence stays the unit test.

## Alternatives

- **The next heartbeat as the round** (reads accumulate until the heartbeat
  timer): fewer rounds under light load, but a lone read waits up to a heartbeat
  interval for nothing.
- **Joining the outstanding round in the same tick:** unsafe in an asynchronous
  model, because the round's messages left before the read arrived; it would
  rest on a latency of at least one tick.
- **A batch timer** that starts a round one tick after the first read: every read
  pays a tick, and the node gains a timer.
- **Waiting reads also ride any later broadcast** (a heartbeat or a write's
  replication), not only the confirmation: sooner when a broadcast falls inside a
  round trip, but two triggers instead of one; with a heartbeat of 8 and a round
  trip of 4 it would seldom help.
- **The read index fixed when the round starts:** as safe, and fresher for a
  follower's grant. Fixing it when the read is served keeps Ongaro's order of
  steps 2 and 3 for each read, and makes the index independent of batching.
- **Re-checking a waiting `LEASE` read against a lease that began meanwhile:**
  safe and sometimes sooner, one more branch; the read was a fallback when
  served.
- **Re-checking the outstanding round whenever the membership changes** (after a
  configuration entry), with batching only: waiting reads would be answered
  sooner after a shrink, but it adds a second trigger, and batching would then
  change a behavior that is not about batching: without batching such reads
  also wait for the next read (see Limits).
- **A stale-read experiment with batching** (EXP-0022's demo): its cut-off leader
  confirms no round, so neither arm can answer a stale read; it would measure
  nothing about batching.
- **Batching always:** it would change every read trace and the datasets of
  EXP-0022, EXP-0026, and EXP-0028.

## Consequences

- `consensus`: `RaftConfig.batchReads`. `RaftNode` keeps the reads that wait for a
  round in a list of their own, fixes a read's index when it serves the read,
  judges the outstanding round again before a read waits, and starts the next
  round when the outstanding one is answered.
- `experiment`: `Metric.Group.ROUNDS` with `PROBE_ROUNDS`; `ClusterShape` keeps
  the flag.
- `app`, `visualization`: `batchreads=on`, the catalog's names, the lab header.
- **Limits:**
  - one round outstanding: a read that arrives during a round waits up to one
    more round trip; in the readers demo at jitter 0, in `read-index` mode only
    the first window's eleven waiting reads pay it, 4 ticks each, and in
    `follower` mode it costs 32 or 44 read ticks in all (EXP-0031 derives both);
  - the follower's `readindex` timer (the minimum election timeout) was sized for
    one round at the leader; a request may now wait about two;
  - it relies on ADR-0018 item 4 as corrected in v1.14 (only a reply in the term
    of the request it answers echoes a round) and on rounds that only grow
    within an incarnation;
  - a leader whose membership shrinks to itself while reads wait answers them
    only when the next read arrives or a client retries, with or without
    batching: no peer is left to echo the round;
  - load is counted in messages, not in what they cost.

## Validation

- **Server** (scripted peers): one round for the reads that waited; a late echo
  of the outstanding round answers no waiting read; a waiting follower request's
  read index is the commit index when it was served; a step-down refuses the
  waiting reads; a crash loses them; a transferring leader serves the reads it
  accepted; a lease read answered at once during a round, and a fallback that
  waits; requests from two followers and a query sharing a round; a single
  server never waits; a membership that shrinks to the leader while a read waits;
  batching off changes nothing.
- **Cluster**, over seeds with jitter, loss, crashes, and partitions: never a
  stale read; every read answered without loss.
- **Demos:** golden masters checked by hand for `readers read-index` and
  `readers follower` with `batchreads=on`.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0018](0018-read-only-queries.md) (probe rounds, item 4 as corrected
in v1.14), [ADR-0022](0022-client-features.md) (follower reads), and
[ADR-0024](0024-lease-reads.md) (lease rounds); measured against
[EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md). Source:
Ongaro 2014, §6.4 (p. 73) and §6.4.1 (p. 74).

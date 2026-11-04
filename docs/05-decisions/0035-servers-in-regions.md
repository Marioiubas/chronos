---
title: "ADR-0035 — Servers in regions, and serializable reads at a near server (v1.24)"
type: adr
status: accepted
created: 2026-10-27
updated: 2026-11-03
tags: [chronos]
---

# ADR-0035 — Servers in regions, and serializable reads at a near server (v1.24)

## Context

The seventh of the eleven milestones the owner chose after v1.17 ("okay go ahead
with candidates 1-11 in order"): per-link latency, "so that a follower read can
be nearer than the leader and the follower-read trade-off can turn", from
[EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md) and
[EXP-0031](../06-experiments/EXP-0031-one-round-for-many-reads.md).

Every link has had one latency. [ADR-0006](0006-virtual-network-model.md) builds
a full mesh; [ADR-0017](0017-latency-in-cluster-lines.md) lets a cluster line
change it, and "A line then means the same latency for every scenario."
[ADR-0022](0022-client-features.md) lists among its limits: "no geographic
latency, so a follower read is never nearer than the leader". EXP-0026 found
that follower reads "trade latency for the leader's load": a read took "about
1.7 times as long at a follower". EXP-0031 then found that "Batching makes the
leader the lighter choice. A batching leader carried fewer messages than
follower reads did in every loss-free pair, and answered sooner".

Ongaro 2014 (the copy with PDF SHA-256 `c9b8a814…`):
- §3.9: "One of our requirements for Raft is that safety must not depend on
  timing: the system must not produce incorrect results just because some event
  happens more quickly or slowly than expected. However, availability (the
  ability of the system to respond to clients in a timely manner) must
  inevitably depend on timing." (p. 27)
- §3.9: "In this inequality broadcastTime is the average time it takes a server
  to send RPCs in parallel to every server in the cluster and receive their
  responses" and "The broadcast time should be an order of magnitude less than
  the election timeout so that leaders can reliably send the heartbeat messages
  required to keep followers from starting elections; given the randomized
  approach used for election timeouts, this inequality also makes split votes
  unlikely." (p. 28)
- §3.10: "in a WAN deployment, servers in a primary datacenter may be preferred
  in order to minimize the latency between clients and the leader" (p. 28).
- §10.2: "the latencies of today's networks can vary from 5 µs round trip times
  in highly optimized datacenter networks to 400 ms round trip times for
  networks that span the globe" (p. 141).
- §11.7: "The best case for latency is replicating directly from the client to
  the majority of the cluster nearest the client, whereas in leader-based
  algorithms, the client replicates to the leader, then the leader replicates to
  the nearest half of the other servers in the cluster." (p. 163)
- §11.7.1: "the leader has limited resources and may be located inconveniently
  in wide-area deployments", so optimizations may "Decrease latency by avoiding
  the (possibly long) network hop to involve the leader"; and right after the
  list: "Unfortunately, most of these optimizations are in conflict with Raft's
  strong leader approach." (p. 164)
- Appendix A, the answer to quiz question 5 (servers spread over the world):
  "We'd need to set the election timeouts higher: the expected broadcast time is
  higher, and the election timeout should be much higher than the broadcast time
  so that candidates have a chance to complete an election before timing out
  again. The rest of the algorithm does not require any changes, since it does
  not depend on timing." (p. 181)
- §6.4: "(A system that allowed stale reads would only provide serializability,
  which is a weaker form of consistency.)" (p. 72)
- §6.4, on followers serving reads: "these reads would also run the risk of
  returning stale data without additional precautions"; to serve them safely
  "the follower could issue a request to the leader that just asked for a current
  readIndex" (p. 73).

etcd (`api/etcdserverpb/rpc.proto`, tag v3.6.0, lines 470–476), on a range
request's `serializable` field: "Range requests are linearizable by default;
linearizable requests have higher latency and lower throughput than
serializable requests but reflect the current consensus of the cluster. For
better performance, in exchange for possible stale reads, a serializable range
request is served locally without needing to reach consensus with other nodes
in the cluster."

**What a nearer follower can change.** A follower read (ADR-0022) is the
safe version of p. 73: the follower asks the leader. For a reader `c`, its
server `F`, and the leader `L`, with `d` the one-way latency and `M(L)` the
leader's probe round, a read at the leader takes `2·d(c, L) + M(L)` and a
follower read `2·d(c, F) + 2·d(F, L) + M(L)`, plus any wait for the follower's
next request. Whenever latencies obey the triangle inequality,
`d(c, L) ≤ d(c, F) + d(F, L)`: a follower read is never faster. Nearness can
still change the traffic between regions: a follower batches the queries of its
readers into one request, so follower reads can carry fewer far messages than
one round per read at the leader. In the development runs that shaped EXP-0039
(seeds 1–100), unbatched follower reads rarely beat a leader that batches its own
rounds ([ADR-0027](0027-one-probe-round-for-many-reads.md)), batched ones often
did at a far latency of 4, and neither did once the far round trip reached the
follower's give-up time. A nearer server can make a read faster only if the
read does not involve the leader, which is what p. 72 calls serializability
and etcd offers as an option; §11.7.1 lists avoiding the hop to the leader
among optimizations it finds mostly "in conflict with Raft's strong leader
approach".

## Decision

### The network

1. **Servers in regions, opt-in.** A new value `network.Mesh(latency, regions,
   far)`: `regions` names one region per node, a lowercase letter, in node
   order. Two nodes in one region are `latency` ticks apart, two in different
   regions `far` ticks, in both directions; `far` is at least `latency`.
   Regions have no shape: every two regions are equally far apart, so no detour
   through a third node is ever shorter than a link. Without regions `far`
   equals `latency` and the mesh is exactly the full mesh ADR-0006 builds
   (`Topology.fullMesh`, the same code).
2. **Nodes after the named ones sit with the first ones in turn.** The `k`-th node
   after the named ones (from 1) sits with node `((k − 1) mod cycle) + 1`. So
   client `i` sits with server `((i − 1) mod cycle) + 1`, where `cycle` is the
   number of servers in the demos and the number of members in the laboratory,
   whose letters name the members and then the spares (clients never sit with a
   spare). In the readers demo the writer sits with n1 and reader `i` with the
   server it reads at in `follower` mode (the server after the `i`-th).
3. **Jitter, loss, and bandwidth compose per link, unchanged.** Each link keeps its
   keyed stream and draw order ([ADR-0007](0007-seeded-variability.md)): loss,
   then jitter, neither depending on the latency. A placed run loses the same
   messages as the run without regions and delivers each one later by exactly its
   link's extra latency. [ADR-0034](0034-message-sizes-and-chunked-snapshots.md)'s
   bandwidth adds `floor(p / B)` on top, as before.
4. **Timing is stated, not enforced** (§3.9). The model refuses no far latency.
   On a placed cluster a leader confirms a round when its nearest majority
   answers; where that majority needs a far server, a round takes two far
   latencies. The consequences for CheckQuorum, the follower's read-index
   give-up, leases, and elections are limits below, measured where they matter.

### Plans, demos, command line, laboratory

5. **Cluster lines.** `cluster nodes=N timeout=MIN-MAX heartbeat=H latency=L
   regions=LETTERS far=F`: regions and far together, right after `latency=`,
   which they need (the latency within a region) and qualify, and before
   ADR-0034's `bandwidth=`; one letter per node of the line. Either every
   cluster line names regions or none does. The run tables gain the identity
   columns `regions` and `far` after `latency`; tags and captions add
   `-regions-LETTERS-farF` after `-latL`.
6. **Demos, the command line, scripts.** Every Raft demo and `lab` take
   `regions=LETTERS far=TICKS`, together (five letters for the demos, 2 ticks
   within a region), written after `bandwidth=` in the usage. A report's name
   ends with `-regions-LETTERS-farF`, after every configuration suffix. Lab
   scripts record `regions=` and `far=` after `drift=` and `bandwidth=`. A script
   whose servers sit in regions keeps its own links on a plan's cluster: a line
   that names a latency is refused, a line without one runs it as recorded, and
   only on the script's own number of servers (its letters name them). A script
   without regions on a line with regions takes the line's, unless it has
   spares: the line's letters name members only, and the script needs a letter
   for each spare too, so it is refused.

### Serializable reads

7. **A new read mode, `serializable`.** A client sends each read first to its
   home server, as in `follower` mode, and after a timeout to the next server.
   Any server, whatever its role, answers a serializable query at once from its
   own state machine, with the index it has applied and its leader hint (the
   target while it transfers). It asks nobody, starts no round, and changes
   nothing. The answer may be stale.
8. **The monitor.** Every answered read must still give the key's value in the
   executed log at its index ([ADR-0018](0018-read-only-queries.md)). The
   linearizability check applies to the modes that promise it: `read-index`,
   `follower`, and `lease` (a stale lease read is a violation whatever broke the
   bound, [ADR-0024](0024-lease-reads.md)); `local` and `serializable` are
   exempt, and `stale_reads` measures them.
9. **Readers demo, catalog, lab.** The readers demo takes `serializable`: reader
   `i` reads at the same home as in `follower` mode. The catalog gains
   `readers-serializable` after `readers-follower` in each of the eight
   configurations (not in the read-batching ones: no round to batch). The lab
   takes `reads=serializable`.

### Measuring

10. **`metrics places`:** `far_messages`, the messages sent on a link slower than
    the network's fastest (0 when every link has one latency), and
    `first_leader`, the number of the first server seen leading (missing when
    none led).
11. **EXP-0039, pre-registered:** EXP-0031's plan with serializable readers added
    (a control that must reproduce EXP-0031's tables), and the five reader arms
    on servers in regions `abbaa`, near 2, far 2, 4, and 8. Far 8 sits exactly on
    the follower's give-up boundary: a follower's read-index round to a leader in
    the larger region takes `2·8 + 4 = 20` ticks, the minimum election timeout,
    and the tie is decided by insertion order (item 4's limits).

## Alternatives

- **A full latency matrix, or coordinates.** Twenty numbers for five servers do
  not fit a plan line or a command line, a matrix may break the triangle
  inequality, and two levels already show the mechanism.
- **A latency per node** (`d(a, b) = w(a) + w(b)`). Always consistent, but it
  cannot place two pairs of servers near each other and far apart.
- **Asymmetric links, latency that changes during a run, per-link bandwidth.**
  Each needs more than this question does (a new fault kind; a queue).
- **A client's own region letter.** One more option for little gain; the rule
  puts each reader near the server it reads at, which is the question.
- **Serializable reads answered by followers only** (a leader or a candidate
  refusing them). The answer is the state after a committed prefix in every
  role, so refusing adds rules and no guarantee, and a client whose home becomes
  the leader would be refused at home and sent on to the next server.
- **A follower that answers only while it heard from a leader lately.** Bounds
  staleness by time but does not prevent it ("even if a follower received a
  heartbeat from a leader, that leader might itself be deposed and not yet know
  it", p. 73), and refuses reads exactly where a far or cut-off server would
  serve them.
- **ADR-0022's rejected alternative, "A follower that answers at once from its
  own state",** is taken up here, as a separate mode with its own name: follower
  reads keep their meaning, and only with regions does nearness pay off.
- **Lease-based reads at followers.** They would need each follower to hold a
  lease from the leader and a bound on drift ([ADR-0024](0024-lease-reads.md),
  [ADR-0029](0029-clocks-continued.md)); a candidate, not this milestone.
- **Timeouts scaled with the far latency** (the readers' client timeout, the
  follower's give-up, the demos' election timeouts). They would change every
  committed schedule's meaning on placed clusters; the experiment measures the
  fixed ones instead.

## Consequences

- New type `network.Mesh`. Every scenario builds its links through it; a
  uniform mesh calls `Topology.fullMesh` as before.
- `ReadMode` gains `SERIALIZABLE` (last), `linearizable()`, and `readsAtHome()`;
  `ClientPolicy` gains `readingAt(server, mode)`; `RaftNode` answers serializable
  queries first in its query handler and changes nowhere else; the monitor's
  read check uses `linearizable()`.
- `ClusterShape`, `LabSetup`, and `LabScript` gain regions and far; `Metric`
  gains the `places` group, last.
- **Limits:**
  - two latency levels, symmetric, fixed for the run; regions have no shape;
  - clients sit with a member by number; a client's first guess for writes and
    `read-index` reads stays n1;
  - timing is not enforced. A leader whose nearest majority is far confirms
    a round in two far latencies, so: CheckQuorum
    ([ADR-0013](0013-checkquorum.md)) keeps such a leader only while that round
    fits in its window; a follower gives up a read-index request after the
    minimum election timeout (ADR-0022), so when the request's round trip to the
    leader and the leader's round reach it, the follower refuses the reads behind
    the request and their clients retry (the readers demo at far 8: 2·8 + 4 = 20
    ticks, the minimum timeout; the give-up timer, armed when the request left,
    fires before the grant that arrives in the same tick, because equal ticks run
    in insertion order, so far 8 sits exactly on the boundary and, under a leader
    in the larger region, a minimum timeout of 21 would refuse nothing; under a
    leader in the smaller one a far home's round, `2·8 + 2·8` = 32 ticks, is
    refused either way); the readers' own 40-tick timer resends a
    read but does not change its read time, because the first answer still
    completes it; a lease (ADR-0024) runs from a round's start, so a leader whose
    round trip plus heartbeat exceeds the lease has gaps in which lease reads
    fall back; and a cluster split evenly across two regions needs a far vote for
    every election (two membership demos, whose first four members `abbaa`
    splits 2–2, at far 8 and 12 in some seeds: "No leader … to place the
    partition around");
  - [ADR-0027](0027-one-probe-round-for-many-reads.md) argued that no experiment
    could expose an unsafe join because a stale answer needs "at least five
    latencies in transit, where no plan's network delays a message by more than
    latency plus jitter". With regions one far message can outlast five near
    ones. The join stays safe (a read waits for the next round); its evidence
    stays the unit test;
  - serializable reads may be stale, may go backwards when a client retries at
    another server (no monotonic reads, §6.4.1), and a server cut off or removed
    answers from its last state for as long as it runs;
    - Later (2026-11-03): a client with `seen=on`
      ([ADR-0036](0036-reads-that-follow-what-a-client-has-seen.md)) gets §6.4.1's
      monotonic reads: a server holds its serializable read until it has applied
      the highest index the client has seen, so the read neither goes back nor
      misses the client's own acknowledged writes. It can still miss other
      clients' writes;
  - a placed lab script runs only on its own number of servers, and a script
    with spares cannot take a cluster line's regions (item 6);
  - the demos' schedules were designed for 2 ticks everywhere (ADR-0017, item 5);
    on placed clusters they run the same schedule;
  - the laboratory takes regions but does not draw them.

## Validation

- **Mesh:** each link's latency, later nodes in turn, validation, a uniform mesh
  equal to `Topology.fullMesh`, and jitter and loss drawing exactly as before.
- **Cluster lines:** columns, cells, format, tag, field order, all or none, and
  validation, with ADR-0034's bandwidth and chunk on the same line; every wither
  keeps the regions; `far_messages` on hand-built traces.
- **Server, against scripted peers:** serializable reads answered at once by a
  follower, a candidate, a new leader before its no-op commits, and a leader
  transferring leadership (with the target as hint), with the index applied; a
  `read-index` query refused by a follower and by the transferring leader as
  before.
- **Client:** reads go home first and to the next server after a timeout.
- **Monitor:** a stale serializable read measured, not a violation; a wrong value
  a violation in every mode.
- **A property test:** serializable readers on servers in regions under crashes,
  partitions, jitter, and loss in four configurations: no violation, every
  value matching the log at its index.
- **Demos:** `read_ticks` derived by hand per leader and far latency; far equal to
  near gives the run without regions, trace for trace; every catalog demo on a
  placed cluster; the command line, the lab (its read model shows a serializable
  client's home; every `LabSetup` wither keeps the regions), and scripts.
- **Golden masters checked by hand:** `readers serializable`, `readers follower
  regions=abbaa far=8`, and a plan over regions.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0006](0006-virtual-network-model.md) (the mesh) and
[ADR-0017](0017-latency-in-cluster-lines.md) (its latency becomes the latency
within a region). Revisits an alternative of
[ADR-0022](0022-client-features.md), whose follower reads it keeps. Uses
[ADR-0018](0018-read-only-queries.md) (read modes and the read check),
[ADR-0007](0007-seeded-variability.md) (link streams),
[ADR-0013](0013-checkquorum.md), [ADR-0024](0024-lease-reads.md),
[ADR-0027](0027-one-probe-round-for-many-reads.md), and
[ADR-0034](0034-message-sizes-and-chunked-snapshots.md) (bandwidth). Gives
[ADR-0033](0033-automatic-transfer-target.md)'s open question (a target by place)
a place to stand. Sources: Ongaro 2014, §3.9 (pp. 27–28), §3.10 (p. 28), §6.4
(pp. 72–73), §6.4.1 (pp. 74–75), §10.2 (p. 141), §11.7 (pp. 163–164), and
Appendix A (p. 181); etcd `rpc.proto` (v3.6.0), as above.

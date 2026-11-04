---
title: "ADR-0036 — Reads that follow what a client has seen (v1.25)"
type: adr
status: accepted
created: 2026-11-03
updated: 2026-11-03
tags: [chronos]
---

# ADR-0036 — Reads that follow what a client has seen (v1.25)

## Context

The eighth of the eleven milestones the owner chose after v1.17 ("okay go ahead
with candidates 1-11 in order"): reads ordered after a client's own writes, on
top of v1.17's FIFO order ([ADR-0028](0028-fifo-client-order.md)).

ADR-0028 left it open. Among its alternatives: "Ordering reads with writes: not
part of §11.1.2's statement; left open." Among its limits: "reads are not
ordered with writes". [ADR-0035](0035-servers-in-regions.md) added reads that
ask nobody: "serializable reads may be stale, may go backwards when a client
retries at another server (no monotonic reads, §6.4.1)". Such a read can also
miss the write its own client has just been told succeeded: the client heard
from the leader, its home server hears of the commit only with the leader's next
message.

Ongaro 2014 (the copy with PDF SHA-256 `c9b8a814…`):
- §6.4: "Linearizability requires the results of a read to reflect a state of
  the system sometime after the read was initiated; each read must at least
  return the results of the latest committed write. (A system that allowed
  stale reads would only provide serializability, which is a weaker form of
  consistency.)" (p. 72)
- §6.4.1, on leases: "If the assumptions are violated, the system could return
  arbitrarily stale information." (p. 74)
- §6.4.1, continued: "Fortunately, a simple extension can improve the guarantee
  provided to clients, so that even under asynchronous assumptions (even if
  clocks were to misbehave), each client would see the replicated state machine
  progress monotonically (sequential consistency). For example, a client would
  not see the state as of log index n, then change to a different server and see
  only the state as of log index n − 1. To implement this guarantee, servers
  would include the index corresponding to the state machine state with each
  reply to clients. Clients would track the latest index corresponding to
  results they had seen, and they would provide this information to servers on
  each request. If a server received a request for a client that had seen an
  index greater than the server's last applied log index, it would not service
  the request (yet)." (pp. 74–75)
- §11.1.2: "If a client pipelines multiple requests, Zab guarantees that they
  are committed in order (if at all); this property is called FIFO client
  order." (p. 149)

The extension is stated as monotonic progress: a client never sees the state go
back. Read-your-writes follows from it, because a write's success is one of the
"results they had seen".

ZooKeeper's Programmer's Guide (release 3.9.3, "Consistency Guarantees", fetched
2026-10-28 from `https://zookeeper.apache.org/doc/r3.9.3/zookeeperProgrammers.html`,
SHA-256 `243337c9…`) states the same guarantee for a client that changes server:
"Single System Image : A client will see the same view of the service regardless
of the server that it connects to. i.e., a client will never see an older view
of the system even if the client fails over to a different server with the same
session." It also states what it does not promise across clients: "If client A
sets the value of a znode /a from 0 to 1, then tells client B to read /a, client
B may read the old value of 0, depending on which server it is connected to. If
it is important that Client A and Client B read the same value, Client B should
call the sync() method from the ZooKeeper API method before it performs its
read."

The names read-your-writes and monotonic reads come from the literature on
session guarantees (Terry et al., 1994). That paper was not read for this
decision (no copy could be fetched); nothing here quotes it.

## Decision

### What a client has seen

1. **A client option, `ClientPolicy.seen`** (`seen=on`). The client keeps the
   highest log index any answer has given it: the index a success of its own
   request names (item 3), and the index an answered read was read at. It
   raises it with every such answer it receives, late answers to operations no
   longer outstanding included, and never lowers it. Any retry mode, read mode,
   window, FIFO order or not, registered or not; a client never recovers
   ([ADR-0016](0016-client-retries-and-deduplication.md)), so it keeps it for
   the whole run, across sessions.
2. **Every request carries it.** A tracking client's queries, writes, and
   keep-alives carry `seen`, even 0 (`ClientQuery.seen`, `ClientRequest.seen`);
   registrations carry nothing. A client without the option sends nothing new,
   and every message prints as before.
3. **A success names its index.** The entry of a request that carried `seen`
   keeps it (`RequestId.seen`, printed only when present), and the leader that
   applies it answers the success with the entry's index (`ClientReply.index`,
   printed only when set). A copy ignored as a duplicate is answered with that
   copy's index, above the first execution: more than the client needs, never
   less.
   - Only whether `seen` is present decides whether a success names its index.
     The log keeps the value anyway: every applied entry of a tracking client
     then shows in the trace that the write landed above what its client had
     seen when it sent that copy (item 6). Two copies of one request with
     different values are different `RequestId`s. Deduplication goes by
     client, session, and number, and `identity()`, which held writes and the
     monitor use, drops `seen` as it drops the floor and the predecessor.

### Servers

4. **A server never answers a read below what its client has seen, where it
   would answer from its own state at once:**
   - **`serializable`:** any server, in any role, answers at once if it has
     applied the query's `seen`, and otherwise holds the query until it has,
     then answers from its state with its hint. A held query is volatile (a
     crash loses it) and has no timer: the client's own timeout sends the read
     on to the next server.
   - **`local`:** a leader answers at once if it has applied `seen`, and
     otherwise serves the query by ReadIndex
     ([ADR-0018](0018-read-only-queries.md)): a commit in its term, then a
     confirmed round.
   - **`lease`:** a leader under its lease answers at once only if it has
     applied `seen`; otherwise it serves the query by ReadIndex, as without a
     lease ([ADR-0024](0024-lease-reads.md)).

   Each such query is observed as `QueryHeld`.
5. **ReadIndex reads need no check.** A `read-index` read, a `follower` read
   ([ADR-0022](0022-client-features.md)), and a `local` or `lease` read served
   by ReadIndex get an index at least as high as anything their client has
   seen: every index a client sees was committed before it sent the query, the
   read index is fixed after the query arrived, and a confirmed read index
   covers every index committed before it was fixed. Tracking changes nothing
   in these modes; the monitor checks it.
6. **Writes are appended whatever their `seen`.** A write runs only through a
   leader whose log holds every entry committed before it was appended (Leader
   Completeness), so the copy that runs lands above anything its client had
   seen; a deposed leader may append it lower, but that copy never commits.
   Writes follow the client's reads without a mechanism.

### With FIFO order

7. **On top of ADR-0028.** With FIFO order a write runs only after every write
   its client issued before it, so a read that follows an acknowledged write
   follows every write the client issued before that one too, acknowledged or
   not. Without FIFO order it follows every acknowledged write, but a write
   issued earlier and still in flight may run later. A read is never ordered
   after a write still in flight that no later acknowledged write follows.

### Checks, measurements, demos, and the laboratory

8. **The monitor:** a read whose query carried `seen` is served at an index no
   lower than the first execution of any write of its client whose success the
   client had heard, and no lower than any answer it had heard, before it sent
   that query (in trace order), in every read mode. Clients never recover, so
   the rule holds per client for the whole run.
9. **`metrics seen`:** `missed_own_writes` and `backward_reads` (measured for
   every client, tracking or not) and `held_reads` (`QueryHeld` observations).
10. **The demo:** `read-back MODE [seen=on]`: four clients, each writing its own
    key and reading it back six times, one operation at a time, client `i`
    reading at server `i`, the server it sits with on a mesh with regions. The
    catalog has `read-back-read-index`, `read-back-follower`, and
    `read-back-serializable`, then the same three with `-seen`, in the eight
    configurations, after the readers demos; `-seen` is a scenario parameter,
    before the configuration's suffixes, as `-fifo` is.
11. **The laboratory:** `seen=on` on the command line and in the script header
    (after `fifo=on`) for clients; it needs clients. A hold shows as a
    `QueryHeld` note in the event log.
12. **EXP-0040, pre-registered:** EXP-0039's regions plan with the six read-back
    arms added: a control that must reproduce EXP-0039's tables, and the
    read-back clients at a near home with the leader 2, 4, or 8 ticks away.

## Alternatives

- **Track only the writes' indexes** (read-your-writes alone). It saves one line
  in the client, but departs from §6.4.1, which tracks every result, and a
  client that changed server could still see the state go back.
- **Name the writes by sequence number,** as FIFO order names a predecessor. One
  number covers several writes only with FIFO order or one operation at a time;
  a server learns it from its session record, which an expiry or an eviction
  ([ADR-0023](0023-session-expiry.md), [ADR-0030](0030-sessions-continued.md))
  removes; and a number does not say how far a server must have applied.
- **Order reads after the client's writes still in flight** (FIFO order over
  reads and writes alike). A server would have to hold a read until it has run a
  write named by number, with every hazard of the previous item, or the client
  would have to stop sending reads behind its writes. Item 7 states what FIFO
  order already gives.
- **Refuse instead of hold:** the client would go to another server, often the
  far leader, where holding at the near home costs at most one heartbeat.
- **Send the read to the leader instead:** the far trip again.
- **A server timer for held reads:** the client's timeout already bounds the
  wait.
- **Hold local and lease reads as serializable ones are held.** Safe too: a held
  read is answered only at or above `seen`, whatever the leader's role by then.
  At a new leader it costs one confirmation round less: a hold is answered as
  soon as the no-op commits, where ReadIndex then confirms a round. ReadIndex
  was chosen so that a tracked local read below `seen` is linearizable, and so
  that a deposed leader refuses it once it hears the higher term (a follower's
  reply, or CheckQuorum) instead of keeping it; a deposed leader in a minority
  with CheckQuorum off hears nothing, and then both wait for the client's
  timeout.
- **A hold in the ReadIndex modes too** (a read index of at least `seen`): it
  changes nothing in a correct run (item 5).
- **Every success names its index,** tracking or not: every earlier trace would
  change.
- **Keep a flag instead of the value in the log** (`RequestId.seen`): the same
  behavior, but the trace would no longer show where each tracked write landed
  against what its client had seen (item 3).
- **Hold a write whose leader has applied less than `seen`** (writes follow
  reads): the copy that runs already lands above it (item 6).
- **Causal order across clients** (one client hands another what it has seen,
  as ZooKeeper's `sync()` serves): the model has no channel between clients, and
  a linearizable read gives a client every acknowledged write already.

## Consequences

- `consensus`: `ClientPolicy.seen`; `ClientQuery.seen`, `ClientRequest.seen`,
  `RequestId.seen`, `ClientReply.index`; the observation `QueryHeld`;
  `RaftClient` tracks and sends; `RaftNode` holds, falls back, and answers
  successes with their index; `Reads` records what each client had seen when it
  sent each query; a monitor rule.
- `experiment`: `Metric.Group.SEEN`, last.
- `app`, `visualization`: the `read-back` demo and its catalog names, the lab's
  `seen=on`.
- **Limits:**
  - only acknowledged writes, and with FIFO order the writes issued before one
    (item 7); a read may miss a write still in flight;
  - indexes, not values: the guarantee is about the states a client reads, not
    the values it wrote. An earlier write of the same client that runs again
    later (an at-least-once retry, ADR-0016, or a write that ran in an expired
    session and runs again in the new one, ADR-0028) may overwrite a later
    write of the same key; a tracked read then returns the earlier value,
    correctly by item 8;
  - what one client saw, not what others wrote: a tracking client's
    serializable read can still be stale with respect to another client's
    acknowledged write (EXP-0040 measures it), and a lease read beyond the
    bound is still a linearizability violation for everyone else;
  - a held read waits at a server that is cut off, removed, or a spare until the
    client's timeout sends it on. The server keeps it, one entry per attempt
    sent to it, until it applies that far or crashes, so at a server that never
    will (a spare never added, a removed server, one cut off for good) held
    reads stay for the whole run (the v1.25 plan audit's random search ended
    with 143 642 of its 226 479 serializable holds still open, every one at a
    server that never applied that far). Harmless for safety and in finite runs;
    in a long laboratory session with such a server as a client's home, the list
    grows;
  - a duplicate's success names the duplicate's index, so the client may wait
    for more than it needs;
  - registrations carry nothing, and a registration's answer raises nothing;
  - the laboratory shows `seen=` in the event log and holds as `QueryHeld`
    notes; the inspector does not show a client's index.

## Validation

- **Values:** what prints only when set, validation, `identity()` without
  `seen`, every policy wither keeping it.
- **Server, against scripted peers:** a serializable read held until applied; a
  recovered server, which has applied nothing, holding a tracked read and
  answering an untracked one from index 0; a read held before a crash not
  answered after the recovery; a new leader serving a tracked local read by
  ReadIndex; a transferring leader answering a held read with its target as
  hint; a leader under lease serving a tracked lease read by ReadIndex; a
  success naming its index only for a request that carried `seen`, and a
  duplicate's success naming the duplicate's index.
- **Client:** it sends the highest index any answer gave it, late answers
  included, and never lowers it; its keep-alives carry it.
- **Monitor:** hand-built traces of a missed write, a read that went back, an
  untracked read (measured, not a violation), a query sent before the success
  it would need, and a read answered by an earlier attempt judged by that
  attempt.
- **A property test:** tracking clients in every read mode, FIFO order among
  them, on servers in regions under crashes, a recovering home, partitions,
  jitter, loss, and drift beyond a lease bound: no read misses what its client
  saw.
- **Demos:** read times derived by hand per leader and far latency; the first
  hold at far 8 derived from the trace; the linearizable modes the same run with
  and without the option; the command line, the lab, and scripts.
- **Golden masters checked by hand:** `read-back serializable seen=on
  regions=abbaa far=8` and a plan over read-back arms.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0028](0028-fifo-client-order.md) (its open item on reads),
[ADR-0035](0035-servers-in-regions.md) (serializable reads, which it can hold),
[ADR-0018](0018-read-only-queries.md) and [ADR-0024](0024-lease-reads.md) (local
and lease reads, which it can serve by ReadIndex), and
[ADR-0022](0022-client-features.md) (windows; follower reads, which it leaves
alone). Uses [ADR-0016](0016-client-retries-and-deduplication.md) and
[ADR-0023](0023-session-expiry.md) (duplicates and sessions). Sources: Ongaro
2014, §6.4 (p. 72), §6.4.1 (pp. 74–75), §11.1.2 (p. 149); ZooKeeper's
Programmer's Guide (3.9.3), as above.

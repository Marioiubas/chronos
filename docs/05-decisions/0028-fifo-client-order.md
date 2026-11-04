---
title: "ADR-0028 — FIFO client order as an option (v1.17)"
type: adr
status: accepted
created: 2026-10-24
updated: 2026-11-03
tags: [chronos]
---

# ADR-0028 — FIFO client order as an option (v1.17)

## Context

The last of the six milestones the owner chose after v1.11 ("okay go ahead 1-6
in order"): FIFO client order as an option, measured against the reordering
EXP-0026 found.

Since v1.11 a client may keep several writes in flight
([ADR-0022](0022-client-features.md), items 1–4). Item 5 records the price: "Writes
in flight may execute in another order than their client issued them: jitter
reorders messages, and a lost request is retried after later ones. A client's
earlier write can then overwrite a later one." Its alternatives sketched the
remedy: "The leader would have to hold back a request until the client's earlier
ones are in its log, and retries would need the same care."

[EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md) measured it:
at jitter 2 without loss, runs with any reordering were 0, 62, 100, and 100 for
windows 1, 2, 4, and 8 (means 0, 0.88, 3.01, and 6.90). It concluded: "A client
that needs its own writes in order must keep one in flight. A system can promise
FIFO client order instead, as Zab does (§11.1.2); Raft as described does not."

Ongaro's dissertation (the copy read for ADR-0016, PDF SHA-256 `c9b8a814…`):
- §11.1.2, p. 149: "If a client pipelines multiple requests, Zab guarantees that
  they are committed in order (if at all); this property is called FIFO client
  order. For example, this allows a client to issue a bunch of changes and then
  release a lock, all asynchronously; other clients will see the changes
  reflected in the replicated state machine before they see the lock released."
- §11.1.2, pp. 149–150: "Raft and Viewstamped Replication could provide the same
  guarantee as Zab, since their leaders append new entries in order to the log.
  However, some extra care would be required to prevent network and client
  retries from reordering the client's commands to leaders."
- §6.3, p. 71: with concurrent requests a session keeps "a set of sequence number
  and response pairs", and "With each request, the client includes the lowest
  sequence number for which it has not yet received a response" (ADR-0022's
  floor).
- §10.2.2, p. 143, about `AppendEntries` requests reordered on their way to a
  follower: "If the network were to commonly reorder requests, the application
  could benefit from buffering out-of-order requests temporarily until they could
  be appended to the log in order."

A sequence number cannot say which write came before another: a client's reads,
registrations, and keep-alives take numbers from the same counter (ADR-0018,
ADR-0023), and an at-least-once retry takes a new one (ADR-0016).

## Decision

### The client names the write before it

1. **A client option, `ClientPolicy.fifo`** (`fifo=on`), for exactly-once clients
   only; the policy rejects it in the other modes. An exactly-once retry keeps its
   number, so a write can name its predecessor's.
2. **A write names its predecessor while that one has no success.** With FIFO
   order, each write the client sends carries `after`: the current sequence number
   of the write it issued just before, if that write is still outstanding; else 0.
   It is worked out at every send, so a retry names none once the predecessor has
   succeeded. Reads, keep-alives, registrations, and a client's first write name
   none, and a client with a window of 1 never does.
   `ClientRequest(sequence, command, floor, session, after)` prints `after` only
   when set. A request that names a predecessor carries a floor at or below it,
   and the predecessor's number is below its own.
3. **The entry keeps it.** The leader copies `after` into the entry's
   `RequestId(client, sequence, floor, session, after)`, printed only when set. A
   request is still its client, session, and sequence number:
   `RequestId.identity()` replaces `withoutFloor()`.
4. **Registering again.** A FIFO client that registers again after an expiry
   (ADR-0023, item 9) resends its outstanding operations in the order it issued
   them, so each names its predecessor's new number. It completes a write only on
   a success of its current session: a success for a number from before it
   registered again is ignored, as an expired answer about an older session is
   (ADR-0023). Otherwise a late success from the old session would complete a
   write the client has just resent, its successor would stop naming it, and the
   two could run in the new session in the wrong order.

### The leader holds a write back

5. **Appended only after its predecessor.** A leader appends a write that names a
   predecessor only if it already has the predecessor: an entry for it anywhere in
   its log, committed or not, or a record of it in its state machine (it ran, or
   lies below its session's floor), which covers its snapshot. Otherwise it holds
   the write back and observes `RequestHeld`.
6. **Appending releases.** When a leader appends a request, it appends the held
   write that names it, then the one that names that, and so on, and then
   replicates once. A newer copy of a held write replaces it. A copy that names no
   predecessor is appended at once; a held copy of the same write is appended
   again when released, like any retry, and runs once (ADR-0016).
7. **Held writes are volatile.** A leader that steps down refuses them with no
   hint, as it refuses waiting reads (ADR-0018, item 5); a leader that starts a
   transfer refuses them with the target as hint (ADR-0019); a crash loses them.
   The server has no timer for them: the client's retries bring the predecessor,
   or a copy that names none once the predecessor has succeeded.
8. **Followers** refuse FIFO writes like any write.

### Why it holds

- **Order.** A leader appends a write after an entry for its predecessor, or after
  the predecessor ran. By Log Matching, every log that holds the write's entry
  holds the predecessor's entry before it, and every server applies in index
  order: the predecessor runs first, or ran before, or its session had expired
  and then the write does not run either. A copy that names none was sent after
  a success of the client's current session for the predecessor, so the
  predecessor ran at a committed index below any index where that copy can run.
  Along a client's writes, their first executions follow the order the client
  issued them, and a write runs only if every earlier one did: "in order (if at
  all)".
- **Across a session expiry,** first executions still follow that order, and the
  new session's writes run in order among themselves.
- **Progress.** The client's oldest write without a success has a predecessor that
  succeeded, or none, so its next copy names none and is never held. It completes,
  and the next one becomes the oldest.

### Checks, measurements, demos, and the laboratory

9. **The monitor:** a node incarnation runs a request whose entry names a
   predecessor only after it has run that predecessor.
10. **`metrics fifo`:** `held_writes`, the write copies leaders held back.
11. **The demo:** `pipeline WINDOW fifo=on`. The catalog has `pipeline-W-fifo` for
    the four windows in the eight configurations; `-fifo` is part of the scenario's
    name, like the window, so the configuration's suffixes come after it
    (`pipeline-4-fifo-prevote`). The summary line adds `fifo=on` and `held=N` only
    when set.
12. **The laboratory:** the header and the command line take `fifo=on` for
    clients; it needs clients.

### The experiment

13. **EXP-0032, pre-registered:** the four windows without and with FIFO order
    under EXP-0026's three conditions, on held-out seeds 101–200; the arms without
    FIFO order must reproduce EXP-0026's rows. Its main prediction is a pairwise
    one, derived from the rules: without loss and with one leader, a FIFO run
    holds a write exactly when its twin without FIFO order reorders, and is the
    same run otherwise. The counts of runs that hold are then EXP-0026's counts of
    runs that reordered, already published.

## Alternatives

- **Order by sequence number** (append a session's next number only): reads,
  keep-alives, and registrations share the counter, and at-least-once retries take
  new numbers.
- **Refuse a write that came too early:** the client would resend it at once, again
  and again, until its predecessor arrived.
- **Order when entries run:** a state machine that defers a write until its
  predecessor ran makes execution order differ from log order, and every server
  and every snapshot would have to keep the deferred commands.
- **A server flag** (`RaftConfig`): the requests already carry the client's choice;
  a flag would double the catalog and add no behavior.
- **Always naming the predecessor, even after its success:** once a session's record
  is gone (an expiry, ADR-0023) and the predecessor compacted, a leader could hold
  the write for ever, and the client would never hear that its session expired;
  and a window of 1 would send a new field.
- **FIFO order for at-least-once clients:** a retry takes a new number, so its
  successor cannot know which number will be appended.
- **Completing a write on a success from the old session** (as without FIFO order),
  and stating the limit instead: one more anomaly to explain; ignoring it costs one
  condition, gated on FIFO order.
- **Ordering reads with writes:** not part of §11.1.2's statement; left open.
  - Later (2026-11-03): taken up by
    [ADR-0036](0036-reads-that-follow-what-a-client-has-seen.md): a client that
    tracks the highest index it has seen (`seen=on`) reads only from a state at
    or after its acknowledged writes, and with FIFO order also after every write
    it issued before one of them.

## Consequences

- `consensus`: `ClientPolicy.fifo`; `ClientRequest.after`; `RequestId.after`,
  `identity()`, and `predecessor()`; `RaftClient` names predecessors, resends in
  order, and ignores old-session successes; `Sessions` answers whether it has run a
  request; `RaftNode` holds, releases, and refuses writes; the observation
  `RequestHeld`; a monitor check.
- `experiment`: `Metric.Group.FIFO` with `HELD_WRITES`.
- `app`, `visualization`: the demo option, the catalog's names, the lab header.
- **Limits:**
  - head-of-line blocking: a lost write holds its successors until its retry
    arrives; their own timers may fire meanwhile and move the client's guess;
  - a leader keeps up to a window of held writes per client; a deposed leader that
    does not know it keeps them until it steps down; a held copy that a later copy
    naming nobody made useless also stays until then;
  - the laboratory shows held writes only as `RequestHeld` notes in its event log;
  - a leader looks for a predecessor by scanning its log after the snapshot;
  - reads are not ordered with writes;
  - across a session expiry, a write that ran in the old session without its
    success reaching the client is resent and runs again in the new one (ADR-0023,
    item 9), possibly after later writes that ran in the old session; then its
    value can overwrite theirs;
  - with a session timeout near a request's round trip, a registered FIFO client
    may lose session after session before its oldest write runs, since each new
    session's chain waits for its head; a client without FIFO order loses fewer;
  - the pipeline demo changes leader only under loss; FIFO order across crashes,
    partitions, and expiry is checked by property tests, not measured.

## Validation

- **Values:** `after` printed only when set and validated; `identity()` and
  `predecessor()`; the policy refuses FIFO order outside exactly-once.
- **Client** (scripted servers): a write names its outstanding predecessor, none
  once it succeeded, none with a window of 1, and reads in between are skipped;
  registering again resends in order; a success from the old session, arriving
  after the client registered again, completes nothing.
- **Server** (scripted peers): a write that arrives before its predecessor waits
  and follows it into the log; a chain arriving backwards; a predecessor in the
  log, compacted, or below the floor releases at once; a newer copy replaces a
  held one; a step-down, a transfer, a crash, and a crash after which the server
  leads again; a follower refuses.
- **Monitor:** hand-built traces of a write run before its predecessor (caught),
  after it, and after a snapshot that covers it.
- **Cluster:** FIFO clients over seeds with jitter, loss, crashes, partitions, and
  expiry never reorder their writes.
- **Demos:** golden masters checked by hand for `pipeline 4 fifo=on` without jitter
  and with jitter on seed 1.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0022](0022-client-features.md) (windows and floors; its item 5 stays
the default), [ADR-0016](0016-client-retries-and-deduplication.md) (exactly-once
sessions), and [ADR-0023](0023-session-expiry.md) (registered sessions); measured
against [EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md).
Sources: Ongaro 2014, §11.1.2 (pp. 149–150), §6.3 (p. 71), §10.2.2 (p. 143).

Later (2026-11-03): [ADR-0036](0036-reads-that-follow-what-a-client-has-seen.md)
orders a tracking client's reads after its acknowledged writes, on top of this
FIFO order (its item 7).

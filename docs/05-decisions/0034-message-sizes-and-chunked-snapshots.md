---
title: "ADR-0034 — Message sizes, snapshots in chunks, and no snapshot for a follower one reply behind (v1.23)"
type: adr
status: accepted
created: 2026-10-27
updated: 2026-10-27
tags: [chronos]
---

# ADR-0034 — Message sizes, snapshots in chunks, and no snapshot for a follower one reply behind (v1.23)

## Context

The sixth of the eleven milestones the owner chose after v1.17 ("okay go ahead
with candidates 1-11 in order"): message sizes and chunked snapshots, and no
snapshot for a follower one reply behind, from
[EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md).

[ADR-0020](0020-snapshots-and-log-compaction.md) sends a snapshot in one
message. It rejected chunks: "needed for gigabytes, meaningless without sizes",
and listed its limits as "no byte sizes, no chunks". EXP-0024 then found two
costs it could not weigh:
- "Chronos has no message sizes, so a snapshot of four keys and one session
  costs the same as a heartbeat. With real sizes a snapshot can be far larger
  than the entries it replaces; this experiment says nothing about that
  tradeoff."
- "So a threshold reached while a follower is a few ticks behind costs a
  snapshot where an `AppendEntries` with zero to two entries would have done."
  At `T` = 4 the recovered server installed two snapshots in 87 of 100 seeds,
  and at jitter 1 followers one reply behind were sent snapshots even at
  `T` = 32.

Ongaro 2014 (the copy read for ADR-0016, PDF SHA-256 `c9b8a814…d9d0b6`):
- Figure 5.3 (p. 53), the InstallSnapshot RPC: "Invoked by leader to send
  chunks of a snapshot to a follower. Leaders always send chunks in order." Its
  arguments include "offset: byte offset where chunk is positioned in the
  snapshot file", "data[]: raw bytes of the snapshot chunk, starting at offset",
  and "done: true if this is the last chunk"; its only result is "term". The
  receiver: "2. Create new snapshot file if first chunk (offset is 0) 3. Write
  data into snapshot file at given offset 4. Reply and wait for more data
  chunks if done is false 5. If lastIndex is larger than latest snapshot's, save
  snapshot file and Raft state (lastIndex, lastTerm, lastConfig). Discard any
  existing or partial snapshot."
- Its caption (p. 53): "They split the snapshot into chunks for transmission.
  Among other benefits, this gives the follower a sign of life with each chunk,
  so it can reset its election timer. Each chunk is sent in order, which
  simplifies writing the file to disk."
- §5.1 (p. 50), on the index and term Raft keeps of a discarded prefix: "this
  anchors the rest of the log in place after the state machine's state and
  allows the AppendEntries consistency check to continue to work (it needs the
  index and term for the entry preceding the first entry in the log)."
- §5.1.3 (p. 56): "LogCabin writes each snapshot to a temporary file first,
  then renames the file when writing is complete and has been flushed to disk;
  this ensures that no server loads a partially written snapshot on startup."
  And: "The performance of this transfer is usually not very important (a
  follower that needs this state has not been participating in the commitment
  of entries, so it is probably not needed soon; on the other hand, if the
  cluster suffers additional failures, it may need to catch up the follower to
  restore availability)."
- §5.4 (p. 62): "the leader's outbound network bandwidth is usually Raft's
  most precious (bottleneck) resource."
- §10.2.2 (p. 143): LogCabin's leaders send entries "up to one megabyte in
  size. The one megabyte limit is arbitrary, but it is enough to use the network
  and disk efficiently while still providing frequent heartbeats to followers
  (if one RPC got to be too large, the follower might suspect the leader of
  failure and start an election)." And: "The AppendEntries consistency check
  guarantees that pipelining is safe; in fact, the leader can safely send
  entries in any order."

LogCabin (`Server/RaftConsensus.cc`, `master`, fetched 2026-10-27, SHA-256
`0282d0da…0660`):
- The leader keeps the snapshot it started sending: "Open the latest snapshot if
  we haven't already. Stash a copy of the lastSnapshotIndex that goes along with
  the file, since it's possible that this will change while we're transferring
  chunks)." Each request carries at most `SOFT_RPC_SIZE_LIMIT` bytes, and the
  leader resumes where the follower says it is: `peer.snapshotFileOffset =
  response.bytes_stored();` ("Normal path (since InstallSnapshot version 2)").
- The follower: "This request is a sign of life from the current leader. Update
  our term and convert to follower if necessary; reset the election timer." A
  chunk below what it stored is ignored ("Ignoring stale snapshot chunk"), one
  beyond it discarded ("the next byte needed is %lu. Discarding the chunk."),
  and either way the reply says how many bytes it has.

Chronos has no bytes. What its messages carry is replicated state: log
entries, and a snapshot's keys and sessions.

## Decision

### Sizes and bandwidth

1. **Sizes are records.** Every message body has a `payload()`, 0 by default:
   an `AppendEntries` carries one record per entry and an `InstallSnapshot` one
   per record of its snapshot; every other message, and a heartbeat (an
   `AppendEntries` without entries), carries none. A snapshot's records are its
   keys in order, then one per client with a session or a floor
   ([ADR-0016](0016-client-retries-and-deduplication.md),
   [ADR-0022](0022-client-features.md)), then its registered sessions
   ([ADR-0023](0023-session-expiry.md)); its header (index, term, executed
   count, membership, time) is not a record.
2. **An opt-in bandwidth, the same on every link.** The network conditions gain
   `bandwidth` (records per tick; 0, the default, sets no limit). A message
   carrying `p` records is delivered `floor(p / bandwidth)` ticks later than its
   latency and jitter alone would deliver it. It makes no draws, so every
   seeded stream and its order stay as they are. **Links are not queues:** each
   message starts crossing when it is sent, so a small message can overtake a
   large one sent before it, as jitter already allows. A trace header names
   `bandwidth=B` only when it is set; the schema stays 4.

### Snapshots in chunks

3. **An opt-in chunk size,** `snapshotChunk` (records; 0, the default, sends
   ADR-0020's whole snapshot). `InstallSnapshot(term, snapshot, offset, done)`:
   `snapshot` holds only the chunk's records, with the whole snapshot's header;
   `offset` is the position of its first record and `done` marks the last
   chunk. A whole snapshot has offset 0 and `done`, and prints as before.
4. **The leader sends one chunk at a time.** A peer that needs the snapshot
   gets a transfer: a snapshot and an offset. Once the peer holds part of it,
   the transfer keeps that snapshot, as LogCabin does, until the peer holds it
   all or no longer needs it (its next index is past it). Unlike LogCabin, which
   keeps the snapshot it opened even while the peer holds none of it, a
   transfer the peer holds nothing of yet (offset 0) takes the leader's latest
   snapshot; this refinement is Chronos's. Each message the leader would send
   the peer (a heartbeat, a new entry's broadcast) is the chunk at the offset; a
   reply that moves the offset sends the next chunk at once. Becoming leader
   starts with no transfer.
5. **`SnapshotReply(term, index, received)`** answers a chunk that did not
   complete a snapshot: the follower holds the first `received` records of the
   snapshot at `index`. The leader sets the transfer's offset to `received`
   (LogCabin's `bytes_stored`), forward or back. The last chunk is answered as a
   whole snapshot is, with an `AppendReply` whose match index is the snapshot's
   index; that reply ends the transfer.
6. **The follower keeps one part of a snapshot, in memory.** A chunk of the
   snapshot it holds part of (same index and term) is appended only at an
   offset equal to the records it holds; a first chunk (offset 0) of another
   snapshot replaces the part; any other chunk changes nothing. (LogCabin's
   follower keys its part on bytes alone; Chronos keys it on the snapshot's
   index and term.) The last chunk completes the snapshot, which is installed
   exactly as ADR-0020 item 6 installs a whole one. A chunk of a snapshot the
   follower's commit index already covers is answered at once, as a whole one
   is. Every chunk of the current term is leader contact (the election timer,
   the leader hint). A crash loses the part: no server loads a partly received
   snapshot.
7. **A chunk's answer is hearing from the follower.** A `SnapshotReply` of the
   leader's term counts for CheckQuorum
   ([ADR-0013](0013-checkquorum.md)), as a refused `AppendReply` already does,
   for the automatic transfer's "heard from lately"
   ([ADR-0033](0033-automatic-transfer-target.md)), and for the timeline's
   `confirmed` series ([ADR-0025](0025-confirmed-leader-under-loss.md)). One of
   an earlier term counts for none of them. Like ADR-0020's reply, it carries
   no probe round, so it confirms no read and extends no lease
   ([ADR-0018](0018-read-only-queries.md),
   [ADR-0024](0024-lease-reads.md), [ADR-0027](0027-one-probe-round-for-many-reads.md)).
8. **A learner's chunks are progress, counted once.** A change's catch-up timer
   ([ADR-0021](0021-membership-changes.md)) restarts when its slowest learner's
   progress grows: the lowest match index, then, among the learners at it, the
   fewest records any has held (as [ADR-0032](0032-joint-consensus-and-catch-up-ahead.md)'s
   slowest learner, extended to records). Every peer's records held are a
   high-water mark: the most records of a snapshot it has said it holds since
   its match index last grew; a server caught up ahead keeps its mark when its
   change starts. A learner receiving a large snapshot in chunks is
   not aborted for it, and one that loses its part (a crash) and receives it
   again makes no progress until it passes the most it held before, so it
   cannot keep a change pending for ever.

### No snapshot for a follower one reply behind

9. **An opt-in anchor,** `snapshotAnchor`. When a peer's next index is at or
   below the leader's snapshot index, the leader sends an `AppendEntries`
   anchored at the snapshot (`prevLogIndex` the snapshot's index, `prevLogTerm`
   its term, the entries after it) instead of the snapshot, if:
   - it already sent that peer an `AppendEntries` reaching the snapshot's index
     in its term (it keeps the highest index it sent each peer);
   - it had no refusal from the peer since (a refusal sets that index back to
     the peer's match index); and
   - it heard from the peer within the minimum election timeout (ADR-0033's
     rule; a `SnapshotReply` counts, item 7).

   Such a peer most likely holds the entry, and its acknowledgement is on its
   way. The message is an ordinary `AppendEntries`, so its consistency check
   decides: a peer holding the entry appends; one that does not refuses, and the
   leader sends the snapshot next.

### Checking and measuring

10. **The monitor compares final states.** Servers that applied through the
    same index hold the same state machine (keys, clients' sessions and floors,
    registered sessions, commands executed), however each got there: applying
    entries, restoring its snapshot, or installing one whole or in chunks. No
    earlier check compared state machines.
11. **Metrics `sizes`:** `records_sent` (the records of every message handed to
    the network), `snapshot_records` (those of `InstallSnapshot` messages), and
    `catch_up_ticks` (for each recovery of a server, the ticks until it applied
    the highest index any server had applied when it recovered, summed;
    missing when it crashed again first or the run ended before).
12. **Plans:** a `cluster` line may name `bandwidth=B` after its latency and
    `chunk=C` after its threshold, each in every line or none, each adding a
    column. A cluster's bandwidth joins each run's network conditions.
13. **Command line and laboratory:** the Raft demos and `lab` take
    `bandwidth=B`, `chunk=C`, and `anchor=on|off`; `flood` refuses a bandwidth,
    since its notes carry no records. A lab script's header carries the three,
    written only when set (after the drift, the threshold, and `batchreads`).
    Report names gain `-chunkC` after `-snapshotN` and `-anchor` after
    `-batchreads`.
14. **A demo with a growing state:** `catch-up wide=on` gives each write a key
    of its own (`k01=1` … `k36=36`), so a snapshot carries as many records as
    the entries it replaces. Catalog: `catch-up-wide` after `catch-up` in each
    configuration, and `catch-up-anchor` and `catch-up-wide-anchor` (each
    configuration's suffix before `-anchor`) after the batching readers.
15. **A pre-registered experiment
    ([EXP-0038](../06-experiments/EXP-0038-message-sizes-and-chunked-snapshots.md)):**
    the anchor on EXP-0024's plan, and records and catch-up time over state
    width, bandwidth, and chunks.

## Alternatives

- **Bytes:** a serialization format invented for the purpose. Records count
  what the trade-off is about, entries against state, and can be counted by
  hand from a trace.
- **Rounding up** (one tick more for any message with a record): every
  `AppendEntries` with one entry would slow by a tick, and the catch-up demo's
  writer, near saturation at jitter 1 (EXP-0024's H1), fell behind
  (development, jitter 1: with a ceiling at bandwidth 2, 45–48 of 100 runs
  converged, against 100 with the floor; at bandwidth 1, where the two rules
  coincide, 42–47).
- **Links as queues:** would show head-of-line blocking, p. 143's RPC "too
  large" that delays heartbeats. But a leader resends the snapshot with every
  heartbeat while a peer lags (ADR-0020), so a queue to a crashed peer would
  fill with copies; a faithful model would also need a leader that stops
  sending to an unresponsive peer.
- **A bandwidth per link or per sender** (p. 62's outbound link): needs a queue
  too, or per-link parameters.
- **Several chunks in flight:** Figure 5.3 sends them in order; LogCabin sends
  one per request.
- **Restarting a transfer with the latest snapshot after each compaction:** a
  peer could never finish while a small threshold keeps compacting.
- **An `AppendReply` for every chunk:** its match index cannot say "part of a
  snapshot".
- **Keeping a partial snapshot across a crash:** p. 56's temporary file is
  never loaded on startup; a lost part costs a restart of the transfer.
- **A chunk's answer as hearing for CheckQuorum only, not for the automatic
  transfer's choice:** a member answering every chunk would then be
  unavailable for the choice while CheckQuorum counts it; one notion of
  hearing is simpler to explain. Its cost is a limit below.
- **Counting every regain of a lost part as a learner's progress:** a learner
  that keeps losing its part would restart the catch-up timer for ever, so its
  change would be neither committed nor aborted.
- **Anchoring without the "heard lately" window:** a leader would send a crashed
  peer anchored `AppendEntries`, with entries, for its whole outage instead of
  the snapshot it will need.
- **An optimistic next index** (p. 143's pipelining, advancing it on send): it
  would avoid these snapshots too, but change every run's messages; the anchor
  changes only the messages it saves.
- **Keeping trailing entries after a snapshot:** changes what every server keeps
  (EXP-0024's bound on logs) and compaction itself; the anchor keeps nothing.

## Consequences

- `MessageBody` gains a default method; `NetworkConditions` and `RaftConfig`
  gain components (the old constructors stay); `ClusterShape` gains two optional
  fields.
- New types: `RaftMessage.SnapshotReply`; `InstallSnapshot` gains two
  components; `Snapshot` gains `records`, `slice`, and `append`.
- `RaftNode` keeps a partial snapshot, volatile, and as leader a transfer, the
  most records each peer has said it holds, and the highest index sent for each
  peer.
- `violations()` compares final states in every run.
- With every option off, every trace, fixture, and committed dataset is
  unchanged.
- **Limits:**
  - records, not bytes; a header costs nothing; one bandwidth for all links;
  - the delay is per message and rounded down, so two one-record messages cost
    nothing where one two-record message costs a tick; at bandwidth 1 every
    entry costs a tick, and the catch-up writer falls behind at jitter 1;
  - messages without records (votes, every reply, client requests and replies,
    `ReadIndex`, `TimeoutNow`) never wait for the bandwidth;
  - no queues, so a large message never delays a heartbeat sent after it.
    Chunks' "sign of life" shows only where a peer starts needing a snapshot
    while it is alive (a learner, a follower just behind); in the catch-up demo
    the copies sent during the outage are already in flight at the recovery;
  - the one gap a bandwidth can open is before the first large message to a
    live follower that just started needing one: it waits up to a heartbeat
    plus `floor(R / bandwidth)` ticks for a snapshot of `R` records. With CheckQuorum
    the leader is on the other side of that gap: if most followers start
    needing a large message at once, their replies can miss a check when
    `R / bandwidth` approaches the election timeout;
  - a lab script run as a plan's scenario takes each run's conditions, so its
    header's `bandwidth=` is replaced by the cluster's or by none, as its
    `drift=` is ([ADR-0029](0029-clocks-continued.md));
  - one chunk in flight per peer; a new leader starts its transfer at offset 0
    and the follower answers with what it holds;
  - a member receiving chunks answers, so it is "heard from lately" for the
    automatic transfer's choice: if it is the most caught-up member heard from
    (for example the only one), the leader starts a transfer to it and appends
    nothing until the transfer's catch-up step has sent it the rest of the log
    or the transfer aborts after the minimum election timeout; before, such a
    request was refused `NO_TARGET` at once;
  - the anchor uses only the leader's view: a peer heard from lately may still
    have lost the entry, which costs one refusal;
  - a transfer can lose the race against compaction: with a small threshold, a
    state as large as the log, and a low bandwidth, each snapshot installed may
    already be too old to continue from, until the writes stop;
  - the final-state check compares the states at the end of a run only, so a
    key overwritten later can hide a wrong install in a run whose keys repeat.

## Validation

- **Network:** delivery ticks with and without a bandwidth; no draws; no queue.
- **Server:** chunks sent in order, resumed from the follower's answer, kept
  across a compaction; the follower's assembly (in order, a gap, a duplicate,
  another snapshot, a crash, a covered snapshot); chunk answers and CheckQuorum,
  of this term and of an earlier one; a learner's chunks for an addition and a
  joint change, and a learner that keeps losing its part; an automatic transfer
  to a member receiving chunks; the anchor (sent, refused, timed out); property
  tests under faults in every configuration.
- **Monitor:** a hand-built final-state violation.
- **Demos:** golden masters checked by hand; metrics derived by hand.
- **Unchanged:** every earlier fixture and committed dataset, byte for byte.
- **A mutation probe and the pre-registered experiment.**

## Relationships

- Extends [ADR-0020](0020-snapshots-and-log-compaction.md) (snapshots) and
  answers the open questions of
  [EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md).
- Uses [ADR-0033](0033-automatic-transfer-target.md)'s "heard from lately" and
  extends it to chunk answers; extends
  [ADR-0013](0013-checkquorum.md), [ADR-0025](0025-confirmed-leader-under-loss.md),
  [ADR-0021](0021-membership-changes.md)'s catch-up timer, and
  [ADR-0032](0032-joint-consensus-and-catch-up-ahead.md)'s slowest learner.
- Measured by [EXP-0038](../06-experiments/EXP-0038-message-sizes-and-chunked-snapshots.md).

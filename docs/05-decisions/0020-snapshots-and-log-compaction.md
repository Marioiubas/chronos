---
title: "ADR-0020 — Snapshots and log compaction (v1.9)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-27
tags: [chronos]
---

# ADR-0020 — Snapshots and log compaction (v1.9)

## Context

The second of the four milestones the owner chose after v1.7 ("lets do 1
through 4 in order").

Every Chronos log grows for ever: a server keeps every entry it ever stored,
and a recovered server rebuilds its state by applying its whole log again.
Ongaro's dissertation, chapter 5 (pp. 48–57), explains why a real system
cannot:
- "Without some way to compact the log, this will eventually cause
  availability problems: servers will either run out of space, or they will
  take too long to start."
- "an operation that sets x to 2 is obsolete if a later operation sets x to 3."

It recommends snapshots for state machines kept in memory (§5.1):
- "Each server takes snapshots independently, covering just the committed
  entries in its log."
- "State machines must also serialize the information they keep for providing
  linearizability to clients" (the sessions of ADR-0016).
- "Raft first stores the state it needs for a restart: the index and term of the
  last entry included in the snapshot and the latest configuration as of that
  index. Then it discards the prefix of its log up through that index."
- "Leaders resort to sending a snapshot only when they have already discarded
  the next log entry needed to replicate entries to the follower with
  AppendEntries" (Figure 5.3, `InstallSnapshot`).
- A follower that receives one usually "discards its entire log"; if the
  snapshot "describes a prefix of its log", the entries after it "are still
  valid and must be retained."
- When to snapshot: "once the size of the log exceeds the size of the previous
  snapshot times a configurable expansion factor"; during development, "after
  applying every log entry".

Membership is still fixed (v1.10 adds changes), so a snapshot has no
configuration to keep yet.

## Decision

### Compaction

1. **Opt in with a threshold.** `RaftConfig` gains `snapshotThreshold`: a
   server takes a snapshot once it has applied that many entries since its
   last one. 0, the default, never compacts, so every earlier trace and dataset
   is unchanged. Chronos has no byte sizes, so the dissertation's expansion
   factor becomes a count of entries.
2. **The state machine is a key-value store.** A server's state is the value of
   each key (the last executed `k=v`), the client sessions, and how many
   commands it has executed. A snapshot is that state at an index:
   `Snapshot(index, term, values, sessions, executed)`, immutable. It prints
   its sessions as ranges of sequence numbers (`n6:1-40`), so a trace line
   stays short.
   - `appliedCommands()` lists the commands executed since the latest
     snapshot (all of them without one); `executedCount()` adds the snapshot's
     count, and the trace's node lines print that, as before.
3. **Each server compacts on its own,** leader or follower. Right after applying,
   if the threshold is reached, it takes a snapshot at its applied index,
   discards every entry up to it, and observes `SnapshotTaken(index, term)`. The
   snapshot is durable, like the log.
4. **Indexes stay absolute.** The log holds the entries after the snapshot; the
   snapshot's index and term anchor the consistency check (the term at the
   snapshot index is the snapshot's term). Reading an entry below it is an
   invalid state and fails.

### Catching up

5. **`InstallSnapshot(term, snapshot)`** replaces `AppendEntries` when a peer's
   next index is at or below the leader's snapshot index. It is one message, not
   chunks: the model has no message sizes. It goes out whenever an
   `AppendEntries` would, so a lost one is resent with the next heartbeat.
6. **A follower handles it like an `AppendEntries` of that term** (an older term
   is refused; a current one counts as leader contact), then:
   - if its commit index already covers the snapshot, it keeps everything;
   - otherwise, if its log holds the snapshot's last entry (same index and
     term), it keeps the entries after it, else it discards its whole log;
   - it loads the snapshot's state, sets its commit and applied indexes to the
     snapshot index, and observes `SnapshotInstalled(index, term)`.

   It answers with an `AppendReply` whose match index is the snapshot index, so
   the leader's progress tracking needs nothing new.
7. **A recovered server starts from its snapshot:** state loaded, commit and
   applied indexes at the snapshot index, observed as
   `SnapshotRestored(index, term)`. It applies only later entries.

### Checking it

8. **The monitor learns snapshots.**
   - Apply order: after a snapshot is installed or restored at `k`, the next
     applied index is `k + 1`.
   - A snapshot is taken only at the node's last applied index.
   - A snapshot's term equals the term of the entry applied at its index
     anywhere.
   - Exactly-once: installing or restoring a snapshot at `k` sets the
     incarnation's executed requests to those executed at indexes up to `k`.
   - Final logs: log matching compares only indexes both logs retain; leader
     completeness counts an index at or below a node's snapshot as held.
9. **`converged()`** means the same last index and term everywhere, every node
   applied through it, and equal entries wherever two nodes both keep one.
   Without snapshots this is the old definition.
10. **The timeline** moves a node's applied index when it installs or restores a
    snapshot.

### Measuring it

11. **Snapshot metrics, as optional columns** (`metrics snapshots`):
    `snapshots_taken`, `snapshots_sent` (`InstallSnapshot` messages),
    `snapshots_installed`, `entries_sent` (log entries carried by
    `AppendEntries`), and `max_log` (the longest log any server keeps at the
    end).
12. **Thresholds in plans:** a `cluster` line may end with `snapshot=N`, in
    every line of a plan or in none; the tables then gain a `snapshot` column
    (as latency in ADR-0017).
13. **Command line and laboratory:** the Raft demos and `lab` take
    `snapshot=N`; a lab script's header carries it (written only when set). The
    read model and the inspector show absolute indexes and the snapshot.
14. **A demo, `catch-up`:** five servers and a writer that is handed a write
    every 10 ticks from t=40, cycling over four keys (`a=1`, `b=2`, `c=3`,
    `d=4`, `a=5`, …), so the state stays at four keys while the log grows.
    The server after the leader at t=60 (or the first tick after with one) is
    crashed then and recovers 240 ticks later; the run ends 140 ticks after the
    recovery. Without snapshots the leader replays the missed entries in
    batches; with `snapshot=N` it has discarded them and must install a
    snapshot.
    - The `client` demo's crash rule ("stored on a majority") counts a server
      whose snapshot covers the entry as storing it, so it keeps its meaning
      with compaction.
15. **A pre-registered experiment (EXP-0024)** over thresholds and loss.

## Alternatives

- **Chunked snapshots** (Figure 5.3's `offset` and `done`): needed for gigabytes,
  meaningless without sizes.
- **The expansion-factor policy:** needs sizes; a count of entries keeps the
  same idea (compact when the log outgrows the state).
- **Snapshots in the log, from the leader** (§5.4): simpler for tiny state, but
  the dissertation's main design is per-server snapshots.
- **Keep the list of executed commands as the state:** compacts nothing; the
  point of a snapshot is that `x=3` replaces `x=2`.
- **Concurrent snapshotting** (copy-on-write, §5.1.1): every event here is
  instantaneous, so a snapshot never blocks anything.
- **A separate reply message:** the leader would duplicate its progress rules;
  an `AppendReply` with the snapshot's index says the same.

## Consequences

- `RaftNode` keeps a durable snapshot and an offset log; every log access goes
  through index helpers.
- New types: `Snapshot`, `RaftMessage.InstallSnapshot`, `SnapshotTaken`,
  `SnapshotInstalled`, and `SnapshotRestored`.
- `RaftConfig` gains a component; `ClusterShape` gains an optional one.
- The monitor, the timeline, `converged()`, and the final-log checks learn
  offsets.
- **Limits:** no byte sizes, no chunks, no concurrent snapshotting; the
  threshold is per cluster.

## Validation

- **Server:** compaction at the threshold and only of applied entries; the
  consistency check across the snapshot boundary; `InstallSnapshot` only when
  needed, with a matching suffix kept or the whole log discarded; an older or
  covered snapshot; recovery from a snapshot; reads and sessions across a
  snapshot.
- **Monitor:** hand-built traces for each new rule.
- **Demo:** golden masters checked by hand with and without snapshots.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Implementation notes (2026-10-21)

The decision stands. Details the code (`65dbbbe`) adds:

- **Replies and probes.** A reply to `InstallSnapshot` carries no ReadIndex
  probe round (ADR-0018), so it confirms no read; the next `AppendEntries`
  does.
- **Entries below a follower's snapshot are skipped:** they are committed
  there, so the leader's are the same. An `AppendEntries` that claims another
  term at the snapshot's own index is refused like any other mismatch.
- **A snapshot goes out whenever an `AppendEntries` would:** on every heartbeat
  and every new entry while the peer lags. In the hand-checked `T` = 8 run the
  leader sent 45 snapshots to the crashed server, all dropped until the one in
  flight at its recovery.
- **The hand-checked runs** (seed 0, no loss), traced line by line:
  - `catch-up`: the leader resends n2 everything from index 4 in batches of
    16. 881 entries carried, 596 of them to n2 while it was down.
  - `catch-up snapshot=8`: the snapshot at 24 sent at t=299 reaches n2 at
    t=301, one tick after it recovered. n2 discards its three entries, loads
    `a=21 b=22 c=23 d=20` with the session `n6:1-23`, and answers match 24.
    282 entries carried; every log ends at five entries after a snapshot at
    32.
  - The two runs send the same number of messages at the same ticks: a
    snapshot takes an `AppendEntries`'s place one for one.
- **A follower one reply behind can be sent a snapshot.** If the leader
  compacts while a follower's acknowledgement is in flight, the follower's
  next index is at or below the snapshot. EXP-0024 found this at jitter 1
  (seed 108). It is correct, and costs a snapshot where a short
  `AppendEntries` would do.
- **`converged()`** compares every member with the one that keeps the most
  entries (the lowest snapshot index), which keeps every index any other
  member keeps. `RaftNode.last()` became package-private for it.
- **The read model** shows absolute indexes; the inspector gains a `snapshot`
  row (`-` without one), and the canvas writes `log 32+5` for a snapshot at 32
  and five entries after it.
- **The `client` demo's crash rule** counts a server whose snapshot covers an
  index where the command was applied. With a threshold of 1 the leader is
  crashed at the same tick as without snapshots, in every mode.
- **Development sweeps,** before EXP-0024: 5340 runs of every kind of demo,
  thresholds 1, 2, 3, and 5, five to seven servers, up to 300‰; no violation,
  and convergence counts close to the runs without snapshots.
- **Not exercised by the demos:** a snapshot restored from a server's own
  disk shows in `handover` and `replicate` with `snapshot=1`, and in the unit
  tests; the `catch-up` demo never restores one.

## Relationships

Extends [ADR-0009](0009-replication-recovery-partitions.md) (replication and
recovery), [ADR-0016](0016-client-retries-and-deduplication.md) (sessions in the
snapshot), [ADR-0018](0018-read-only-queries.md) (the key-value view), and
[ADR-0017](0017-latency-in-cluster-lines.md) (an optional cluster column).
Source: Ongaro 2014, chapter 5.

Later (2026-10-27): [ADR-0034](0034-message-sizes-and-chunked-snapshots.md) gives messages sizes, in records rather
than bytes, and revisits this record's "no chunks" alternative and its limits
"no byte sizes, no chunks": a snapshot may be sent in chunks, and a leader may
send a follower one reply behind an `AppendEntries` anchored at its snapshot
instead of the snapshot, each an option that is off by default. With every
option off this decision is unchanged.

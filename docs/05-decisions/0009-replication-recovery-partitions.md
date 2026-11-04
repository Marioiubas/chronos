---
title: "ADR-0009 — Log replication, recovery, partitions, and client input (v0.4)"
type: adr
status: accepted
created: 2026-10-20
updated: 2026-11-03
tags: [chronos]
---

# ADR-0009 — Log replication, recovery, partitions, and client input (v0.4)

## Context

v0.4 on the [roadmap](../01-project/roadmap.md) covers log replication, a durable-state
model, crashes and recovery, and partitions. Exit evidence: "safety checks under
fault scenarios; no minority commit" (Raft gates R4–R5,
[EXP-0002](../06-experiments/EXP-0002-majority-partition.md)).

v0.3 left these gaps:
- heartbeats are accepted without the log-consistency check;
- there is no commitment or state machine;
- crash-stop has no recovery;
- there are no partitions;
- there is no way for clients to submit commands.

## Decision

### Network and scenario control

1. **Recovery.** `scheduleRecover(at, node)` revives a crashed node. It traces
   `RECOVER`, then calls `NodeBehavior.onRecover`, whose default calls `onStart`.
   Recovering a live node does nothing. The behavior object stands for the node's
   disk plus memory: fields documented as **durable** survive, and `onRecover` must
   reset every **volatile** field. Durable writes are modeled as instantaneous and
   atomic with the callback; torn writes and disk faults are out of scope.
2. **Partitions.** `schedulePartition(at, side)` separates `side` from the other
   nodes in both directions. A new partition replaces the current one, and
   `scheduleHeal(at)` removes it. **Delivery-time rule:** a message is delivered
   only if, at its delivery time, the destination is up and on the same side as
   the source. Otherwise it is dropped as `node-down` or `partitioned` at that time.
   Loss and jitter draws still happen at send time.
3. **Client input.** `scheduleInput(at, node, body)` hands a command to a node
   (`NodeBehavior.onInput`, which by default throws `UnsupportedOperationException`).
   It is traced as `INPUT`, or as `INPUT … node-down` if the node is crashed then.
   Clients are not nodes, so input is never subject to links or partitions.
4. **Trace schema `chronos-trace/4`.**
   - New lines: `RECOVER`, `PARTITION a,b | c,d,e`, `HEAL`, `INPUT`, and drop
     reason `partitioned`.
   - `Crashed`, `Recovered`, `Partitioned`, and `Healed` form the sealed
     `TraceEvent.FaultEvent` group.
   - The footer counts `inputs` and `faults` instead of only `crashes`.

### Raft (Figure 2, complete for fixed membership)

5. **Replication.** The leader keeps `nextIndex` and `matchIndex` per peer, both
   reinitialized on election: `nextIndex` = last index + 1, `matchIndex` = 0.
   - It sends AppendEntries with `prevLogIndex = nextIndex − 1` and its term, at
     most 16 entries, and `leaderCommit`.
   - It sends them on election, every heartbeat, after a client command, and to
     one peer after each reply from that peer that leaves entries unsent.
   - **Clarified in v1.25 (2026-11-03):** "unsent" means at or above
     `nextIndex`, which item 7 sets to `matchIndex + 1` after each success.
     The leader does not track entries in flight: after a success that leaves
     entries above the peer's match index, it sends all of them, those already
     sent and not yet acknowledged included (`RaftNode.onAppendReply`). No
     behavior changes; EXP-0040's message counts show the repeats.
6. **Follower consistency check.** If the follower has no entry at `prevLogIndex`
   with `prevLogTerm`, it replies failure. Otherwise, for each incoming entry:
   - an existing entry with a **different term** is truncated, together with
     everything after it, and the new entry appended;
   - an existing entry with the same term is kept;
   - a missing entry is appended.

   Matching entries are never truncated, so delayed or reordered AppendEntries
   cannot erase anything. The reply reports `matchIndex = prevLogIndex + entries`.
   `commitIndex` becomes `max(commitIndex, min(leaderCommit, matchIndex))`.
7. **Leader on replies.** For a current-term reply:
   - success: `matchIndex = max(matchIndex, reply)` and `nextIndex = matchIndex + 1`;
   - failure: `nextIndex` drops by one (never below `matchIndex + 1`) and the leader
     retries at once.

   Stale replies are ignored.
8. **Commit rule (current term only).** The leader advances `commitIndex` to the
   largest N where a majority, counting itself, has `matchIndex ≥ N` **and**
   `log[N].term == currentTerm` (Raft §5.4.2). On election it appends a `noop` entry
   so that earlier-term entries commit promptly through it.
9. **Apply.** While `lastApplied < commitIndex`, the next entry is applied to the
   state machine (an ordered list of commands) and observed as `Applied(index,
   term, command)`.
10. **Commands.** `ClientCommand(command)` given to the leader is appended and
    observed as `Appended(index, term, command)`, then replicated at once. A
    non-leader observes `Rejected(command, leaderHint)` and does nothing else;
    there are no client retries.
11. **Durable versus volatile, made real.**
    - Durable: `currentTerm`, `votedFor`, `log`.
    - Volatile, reset by `onRecover`: role, votes, leader, `nextIndex`, `matchIndex`,
      `commitIndex`, `lastApplied`, and the state machine.

    The state machine is rebuilt by re-applying from index 1 as commits are learned.
12. **Monitors.**
    - `RaftInvariants.violations` additionally checks **state-machine safety**: no
      two different (term, command) pairs are ever applied at one index, across
      nodes and incarnations.
    - It also checks **apply order**: per node, indexes 1, 2, 3, … with no gaps,
      restarting after `RECOVER`.
    - `RaftInvariants.logViolations(logs, trace)` checks final logs for **log
      matching** (same index and term means an identical prefix) and **leader
      completeness**: every applied entry appears in a majority of final logs and
      in the final leader's log.

### Demos

13. **Demos.**
    - `replicate`: commands to the leader, a follower crash and recovery, and
      convergence.
    - `partition minority-leader|majority-leader` (EXP-0002): a 3/2 split with
      commands on both sides, then healing.

    Each summary reports per-node log length, commit, applied count, and every
    monitor result. Default-seed fixtures are recorded golden masters, with key
    lines checked by hand.

## Alternatives

- **Drop at send time:** a message in flight across a newly cut link would still
  arrive. The delivery-time rule is one simple rule for both crashes and partitions.
- **Persist through a disk object:** more realistic, but it adds I/O modeling
  before durability semantics need it. Field grouping plus `onRecover` keeps the
  rule visible.
- **No no-op entry:** earlier-term entries would wait for the next client command
  to commit; the experiments would then need artificial traffic.
- **PreVote and leadership transfer:** omitted. The disruptive rejoin of a
  partitioned minority is kept, because it is real Raft-without-PreVote behavior,
  and it is documented in EXP-0002.

## Consequences

The trace schema becomes 4, so fixture headers and footers change. Raft now has
safety obligations for logs, and those are checked on every scenario run. Clients
have no retries or deduplication, so there are no exactly-once semantics. Fixed
membership, no snapshots or compaction, and no linearizable reads remain out of
scope.

## Validation

- Facility tests for recovery, partitions, and input.
- Scripted-peer tests for the consistency check, truncation, reordering safety,
  commit and apply, the current-term commit restriction, the no-op, rejection,
  and recovery reset.
- Cluster tests for replication, crash and recovery, and partitions over seeds.
- Monitor tests with fabricated log and state-machine violations.
- EXP-0002 over seeds and both leader placements; a mutation probe.

## Relationships

Builds on [ADR-0008](0008-timers-and-raft-elections.md), [ADR-0007](0007-seeded-variability.md),
and [ADR-0006](0006-virtual-network-model.md). Protocol source:
[Raft paper](https://raft.github.io/raft.pdf) Figure 2, §5.3, §5.4, §8.
[Invariants](../04-distributed-systems/raft-invariants.md)

## Implementation notes (2026-10-20)

The decision stands as written. Recorded here are the details where the
implementation (`777be7c`, `beb036f`, `6e9483a`) is more precise than the text above, so a
reader can match ADR to code.

- **Observation names.** `Appended`, `Applied`, and `Rejected` are the records
  `EntryAppended(index, term, command)`, `EntryApplied(index, term, command)`, and
  `CommandRejected(command, leaderHint)`. They live in `chronos.consensus` next to
  `ClientCommand`.
- **`nextIndex` after a success** is `max(nextIndex, matchIndex + 1)`. A reordered,
  older success reply never moves `nextIndex` backwards.
- **Follower commit** uses the index of the last entry *this message* vouches for
  (`prevLogIndex + entries`), never the local log length. Entries after it may be
  stale leftovers that the leader has not checked.
- **Truncation guard.** A follower that would truncate an entry at or below its
  own `commitIndex` throws `IllegalStateException`. Under Raft this cannot happen,
  so it would expose a protocol bug.
- **Monitor signature.** `RaftInvariants.logViolations(finalLogs, trace)` takes
  every member's final durable log (crashed members included). "The final leader"
  is the first observed leader of the highest observed term.
- **Wiring.** `RaftCluster` (in `consensus`) creates one `RaftNode` per topology
  node and offers read-only views (`currentLeader`, `logs`, `violations`) for the
  demos and tests. It never steers the protocol. Since `6e9483a`, a second
  constructor starts members from given durable logs; the tests use it to show
  that an impossible starting state is reported.
- **Demo output.** Each Raft demo prints one `# node` line per member: up/down,
  term, role, commit index, applied count, and the log as `term:command` entries.
  The final summary line reports convergence and the combined monitor result.

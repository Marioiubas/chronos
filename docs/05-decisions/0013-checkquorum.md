---
title: "ADR-0013 — CheckQuorum (v1.2)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# ADR-0013 — CheckQuorum (v1.2)

## Context

After v1.1 the owner chose the next two milestones (2026-10-21): "start with
checkquorum and continue with time series metrics". This ADR covers the first.

**The problem, measured.** A leader cut off on the minority side of a partition
keeps believing it leads until it hears a higher term. In
[EXP-0002](../06-experiments/EXP-0002-majority-partition.md) and
[EXP-0013](../06-experiments/EXP-0013-prevote-partition.md), it accepts the
command `a=1` that it can never commit, and the client is never told. PreVote
(v1.1) does not change this; it only stops other nodes from raising terms.

**The rule.** Ongaro's dissertation (§6.2, p. 69) gives it:

> Thus, a leader in Raft steps down if an election timeout elapses without a
> successful round of heartbeats to a majority of its cluster; this allows
> clients to retry their requests with another server.

The dissertation states the rule, not its mechanism. A second source shows one
working mechanism: the etcd Raft library (`etcd-io/raft` v3.6.0, `raft.go`):
- every `electionTimeout` ticks, a leader with `CheckQuorum` set checks whether
  a quorum of the cluster was "recently active";
- if not, it becomes a follower in the same term with no leader;
- it then marks every peer inactive again;
- a peer becomes active whenever the leader receives its append or heartbeat
  response, whether it accepts or rejects.

etcd draws its election timeouts from `[electionTimeout, 2·electionTimeout)`, so
its check period is the minimum timeout.

## Decision

### Opt-in, independent of PreVote

1. **`RaftConfig` gains `checkQuorum` (default off).** The three-argument
   constructor means both PreVote and CheckQuorum are off. `withCheckQuorum`
   switches it, as `withPreVote` does. The two options are independent, so
   four combinations exist. With CheckQuorum off, behavior is unchanged, and so
   is every golden master and dataset.

### The leader's check

2. **What counts as hearing from a peer:** an `AppendReply` from that peer
   **in the leader's current term**, whether it reports success or a log
   mismatch. A follower that refuses because of a log mismatch has still
   accepted this leader, so it counts. Replies from earlier terms do not count.
   A reply with a higher term deposes the leader as before.
3. **The check.** On becoming leader, a node:
   - starts an empty set of peers heard from;
   - starts a timer named `quorum` for `electionTimeoutMin` ticks.

   When the timer fires, the leader counts itself plus the peers in the set:
   - **A majority:** it empties the set and starts the timer again.
   - **No majority:** it steps down. It becomes a follower in the **same term**
     with the **same vote** and no known leader. It stops heartbeats and
     restarts its election timer.

   From then on it rejects client commands with no leader hint.
4. **The window is `electionTimeoutMin`.** The quote says "an election
   timeout"; the minimum is when the far side can first elect a new leader. It
   is also the window of PreVote's voter rule, and the period etcd uses.
5. **Fixed windows, as in etcd, not per-peer timestamps.** One set and one
   timer are enough to explain the rule. The cost is detection time: the leader
   steps down between one and two windows after the last reply it received
   (20 to 40 ticks in the demos).
6. **Everything is volatile.** The set is emptied whenever the node becomes
   leader or steps down. Recovery empties it too, and a crash cancels the timer
   like every other timer.

### Monitoring

7. **A new trace check:** a node leads at most one unbroken stretch per term.
   CheckQuorum is the first rule that lets a leader stop leading without a
   newer term, so the monitor now checks that such a node never becomes leader
   again in that term. Only an election can make a leader, and an election
   raises the term. The check holds for every earlier trace too; a crashed
   leader also recovers as a follower of its term. The existing checks are
   unchanged and CheckQuorum must pass them.

### How CheckQuorum is reached

8. **Command line:**
   - `raft`, `replicate`, `partition …`, the new `stale-leader`, and `lab`
     accept `checkquorum=on|off` (default off);
   - a trace's scenario name gains `-checkquorum` after any `-prevote`.
9. **Lab scripts** (`chronos-lab/1`) get a second optional header field,
   `checkquorum=on|off`. A missing field means off, so every existing script
   keeps its meaning and its exact text. `format()` writes the field only when
   it is on, after `prevote=on`.
10. **Experiments:** every demo in the scenario catalog gets `-checkquorum` and
    `-prevote-checkquorum` twins next to the existing `-prevote` twins.

### A scenario that can show the benefit

11. **A new demo, `stale-leader`.**
    - **The cut:** at t=80 the leader is cut off alone from the other four. If
      no node leads at t=80, the schedule starts at the first tick with a
      leader, as in the partition scenario.
    - **Commands to the old leader:** a client sends it one every 10 ticks from
      t=90 through t=160, eight in all.
    - **The other side:** its leader receives one command at t=150, or its
      first node does if it has no leader.
    - **The end:** the network heals at t=170, and the run ends at t=300.

    **Why a new scenario:** in EXP-0002's schedule, the only command to the old
    leader arrives 10 ticks after the cut. That is earlier than CheckQuorum can
    act, which takes at least 20 ticks. EXP-0002 can therefore show
    CheckQuorum's costs but never its benefit.

    **Why the leader alone:** with no second node on its side, the old leader's
    behavior is the only thing that differs between the arms.

### Evidence

12. **Two pre-registered experiments.** Their plans and hypotheses are
    committed before any run:
    - **EXP-0015:** `stale-leader` in all four combinations, plus
      `partition-majority-leader` with and without CheckQuorum, where it should
      change nothing;
    - **EXP-0016:** EXP-0014's loss sweep in all four combinations, to measure
      leaders that step down although nothing failed.

## Alternatives

- **Per-peer last-contact times checked at every heartbeat.** Detection would
  take about one window plus a heartbeat instead of up to two windows. The
  costs are a map of times, a check on every heartbeat, and a rule that is
  harder to state. Fixed windows follow etcd, and the delay is measured.
- **Counting only successful replies.** A reachable follower that is still
  catching up would not count. The leader could then step down while a majority
  is alive and accepting it.
- **The lease rule on real votes** (§4.2.3, which etcd ties to CheckQuorum).
  Under it, a node ignores a higher-term `RequestVote` within the minimum
  timeout of hearing from a leader. Not adopted, for three reasons:
  - it changes the higher-term rule for real votes, which v1.1 kept intact;
  - in symmetric partitions, the higher term still reaches the leader through
    `AppendReply` (ADR-0012, Alternatives);
  - pre-votes already follow the lease rule. The servers it protects against
    (removed members, asymmetric links) are not modeled.

  Revisit it with membership change.
- **CheckQuorum always on, or tied to PreVote.** Either would change every
  golden master. The interaction between the two is what EXP-0015 measures, so
  each needs its own switch.
- **A window of `electionTimeoutMax`.** Detection would be slower, with no
  benefit in return.

## Consequences

- **What changes in the code:** one more timer, one volatile set, and one
  configuration flag. There is no new message type or role. A step-down shows
  in the trace as the leader becoming a follower in the same term.
- **Benefit:** once the old leader steps down, commands it receives are
  rejected visibly instead of being accepted and lost.
- **CheckQuorum bounds the loss window; it does not close it.**
  - Commands that arrive before the step-down are still lost.
  - Client retries with deduplication remain a backlog item.
- **Predicted costs, which the experiments measure rather than assume:**
  - **Under message loss,** a leader can miss a majority's replies for a whole
    window and step down although nothing failed.
  - **Without PreVote,** a leader that steps down on a minority side starts
    elections there and raises its term. On the heal, that term deposes the
    other side's leader. CheckQuorum alone can therefore *create* a disruptive
    rejoin where the minority side used to be quiet. With PreVote, the
    stepped-down node stays in its term.
- **Safety:** stepping down only removes a leader. It never adds a vote, a
  term, or an entry, and the commit rule is unchanged.

## Validation

- **Scripted-peer tests, one per rule:**
  - with no majority of replies in a window, the leader steps down, keeping its
    term and vote;
  - with a majority, it stays leader, and the set starts empty each window;
  - a log-mismatch reply counts, an earlier-term reply does not, and a peer
    counts once;
  - the stepped-down node rejects commands with no hint, sends no more
    heartbeats, and its election timer runs again;
  - with CheckQuorum off, no `quorum` timer ever starts;
  - a single node never steps down;
  - recovery forgets the set.
- **Monitor:** a fabricated trace where a node leads again in the same term is
  reported, and real CheckQuorum runs report nothing.
- **Cluster:**
  - in `stale-leader`, the cut-off leader steps down within two windows, and
    later commands are rejected;
  - in `partition majority-leader`, CheckQuorum changes no leader or term.
- **Packaged:** the existing fixtures are unchanged, plus a golden master for
  `stale-leader prevote=on checkquorum=on`, checked by hand.
- **A mutation probe** over the new code, and the two experiments.

## Relationships

Builds on [ADR-0008](0008-timers-and-raft-elections.md) (timers and
observations), [ADR-0009](0009-replication-recovery-partitions.md) (partitions
and client commands), [ADR-0011](0011-experiment-runner.md), and
[ADR-0012](0012-prevote.md). Sources: the dissertation §6.2, and etcd's
`raft.go`, both in [sources](../08-research/sources.md).

## Implementation notes (2026-10-21)

The decision stands. Details the code (`fe60e2f`, `a107866`, `f026b65`) adds:

- **When the set is emptied** (refines item 6):
  - when a leadership starts, and after each passing check;
  - **not on step-down:** emptying it there would be unobservable, because a
    non-leader ignores replies and the next leadership starts empty anyway;
  - `onRecover` still empties it with every other volatile field, keeping the
    class's contract that recovery resets all volatile state. The mutation
    probe records that reset as equivalent by design.
- **The guard against a `quorum` timer firing on a non-leader** is unreachable,
  because every step-down cancels the timer. It is kept on purpose to fail
  loudly, like PreVote's guard on a leader's election timer.
- **Shared wait for a leader.** `stale-leader` reuses the partition scenario's
  wait for the first leader, extracted as `PartitionScenario.runToFirstLeader`.
  The partition runs are unchanged; EXP-0015's control arm proves it row for
  row.
- **Wider charts.** EXP-0016 charts 20 groups. Charts beyond ten bars are now
  drawn wider, so each label keeps a ten-bar chart's slot.
- **Results:**
  - [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md):
    - lost commands fell from 8 to 1–3;
    - CheckQuorum alone caused a disruptive rejoin, which PreVote prevented in
      39 of 40 pairs.
  - [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md):
    - no step-down at 0–100‰ loss;
    - with PreVote, 12 of 30 runs at 300‰ had a working leader give way.

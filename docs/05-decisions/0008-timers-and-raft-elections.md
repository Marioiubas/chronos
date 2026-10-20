---
title: "ADR-0008 — Node timers, crash-stop, and Raft elections (v0.3)"
type: adr
status: accepted
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# ADR-0008 — Node timers, crash-stop, and Raft elections (v0.3)

## Context

v0.3 on the [roadmap](../01-project/roadmap.md) is "fixed-membership Raft elections
and heartbeats". The [Raft gates](../04-distributed-systems/raft-roadmap.md) R0–R3
require:
- **R1:** term monotonicity, one vote per term, and higher-term step-down;
- **R2:** seeded timeouts, majority counting, split votes, and stale replies and
  timeouts;
- **R3:** a stable leader under stated timing assumptions, and re-election after
  the leader is lost.

The v0.2 network has no timers, no node randomness, no way for a node to report
its state, and no faults. A cluster with a leader never goes idle, so
`runUntilIdle` cannot stop it. The user has authorized autonomous progress through
the roadmap.

## Decision

### Engine and network

1. **Horizon stop rule.** `DeterministicScheduler.runUntil(horizon, budget)` runs
   every event with time ≤ horizon under the same budget rule, leaves later events
   queued, then advances the clock to the horizon. A horizon in the past is
   rejected. `SimulatedNetwork.runUntil` delegates to it.
2. **Timers by name, without cancellation.** `NodeContext.startTimer(name, delay ≥ 1)`
   schedules a firing tagged with a fresh generation number. Starting the same name
   again, or calling `cancelTimer(name)`, makes earlier firings stale. A stale
   firing still runs as a scheduler event (it counts toward the budget) but does
   nothing and is not traced. A valid firing is traced as `TIMER`, then calls
   `NodeBehavior.onTimer`. This is the "timer generation token" approach from the
   Raft roadmap. The scheduler stays unchanged and has no cancel operation.
3. **Per-node randomness.** `NodeContext.draw(bound)` uses the node's own keyed
   stream `SplitMix64.stream(seed, NODE_DOMAIN, node)` (ADR-0007). Node streams are
   independent of link streams and of each other.
4. **Typed observations.** `NodeContext.observe(Observation)` records
   `TraceEvent.Observed(time, node, observation)`. `Observation` is an open marker
   interface, like `MessageBody`. Invariant monitors pattern-match on typed records
   rather than parsing text.
5. **Callback scope.** `send`, `startTimer`, `cancelTimer`, `draw`, and `observe`
   are all allowed only during the node's own callback (extends ADR-0006 rule 5).
6. **Crash-stop.** `SimulatedNetwork.scheduleCrash(at, node)` is scenario control,
   not a node capability. At that time the node stops: `CRASH` is traced, its timers
   become stale, and deliveries to it are recorded as `Dropped(NODE_DOWN)` at
   delivery time. Messages it sent earlier still arrive. Recovery is v0.4.
7. **Trace structure (schema `chronos-trace/3`).** `TraceEvent` gains the sealed
   sub-interface `MessageEvent` (`Sent`, `Delivered`, `Dropped`) plus `TimerFired`,
   `Observed`, and `Crashed`. New lines: `TIMER`, `NOTE`, `CRASH`, and drop reason
   `node-down`. The footer names its stop rule (`idle` or `horizon`) and counts
   timers, notes, and crashes.

### Raft (package `chronos.consensus`)

8. **One node class, role as state.** `RaftNode implements NodeBehavior`. `Role`
   (`FOLLOWER`, `CANDIDATE`, `LEADER`) is a field, not a subclass, because a node
   changes role without changing identity
   ([design decisions](../03-java-oop/design-decisions.md)).
9. **Durable versus volatile.** Durable: `currentTerm`, `votedFor`, `log` (Raft
   Figure 2 "persistent state"). Volatile: `role`, the set of votes, the known
   leader. v0.4 recovery will keep the first group and reset the second.
10. **Messages.** A sealed `RaftMessage extends MessageBody` with `term()`:
    - `RequestVote(term, lastLogIndex, lastLogTerm)`;
    - `VoteReply(term, granted)`;
    - `AppendEntries(term, prevLogIndex, prevLogTerm, entries, leaderCommit)`;
    - `AppendReply(term, success, matchIndex)`.

    Sender identity comes from the envelope, not the body. v0.3 sends only empty
    heartbeats; v0.4 adds entries and consistency checks.
11. **Rules (Figure 2, election subset):**
    - Any message with a higher term updates `currentTerm`, clears `votedFor`, and
      makes the node a follower.
    - A vote is granted only if the request's term equals the current term, the
      node has not voted for someone else, and the candidate's log is at least as
      up to date (§5.4.1, `LogPosition`).
    - Votes are counted by distinct sender, and only replies for the current term
      count. A majority means more than half of the fixed membership.
    - The election timer is reset when the node starts an election, grants a vote,
      or accepts AppendEntries from the current leader. Its value is
      `min + draw(max − min + 1)`.
    - A leader sends heartbeats immediately on election and then every
      `heartbeatInterval`.
    - A candidate that receives AppendEntries for its own term steps down. A leader
      that receives one fails explicitly, because that would mean two leaders in
      one term.
12. **Observation and monitor.** `RaftNode` emits a `RaftState(term, role, votedFor,
    leader)` observation whenever any of those values changes. `RaftInvariants`
    checks a trace for:
    - at most one leader per term;
    - non-decreasing terms per node;
    - `votedFor` never changing within a term;
    - every leader having a majority of observed votes in its term.
13. **Demo.** `java -jar chronos.jar raft [seed=N] [jitter=TICKS] [loss=PER_MILLE]`
    runs five nodes on a full mesh until t=80, crashes the current leader, and
    continues to t=160. Its footer reports leaders per term and the invariant
    result. The default seed's fixture is a recorded golden master, with key lines
    checked by hand.

## Alternatives

- **Add cancellation to the scheduler:** a priority queue would need removal or
  lazy deletion. Generation tokens keep the scheduler minimal and make staleness
  explicit.
- **Free-text notes instead of typed observations:** monitors would parse strings,
  which is fragile and untyped.
- **A subclass per role:** identity and durable state would have to be copied
  between objects on every transition.
- **Logs and recovery in v0.3:** too much in one step. The log type and freshness
  rule are included now because vote safety depends on them.

## Consequences

The trace schema becomes 3, and the flood fixtures change only in their header and
footer. Leader election is a liveness observation under stated timing assumptions:
heartbeat interval < minimum timeout, small latency, and a connected majority. It
is not guaranteed under arbitrary loss. Crash-stop without recovery cannot test the
durable-state rules; that waits for v0.4.

## Validation

- Scheduler horizon tests; timer, draw, observation, and crash tests.
- Scripted-peer Raft tests for vote discipline, stale terms, log freshness,
  step-down, and duplicate or stale replies.
- Cluster tests: one stable leader, re-election after a crash, and a split vote
  (found by seed search) that resolves.
- Monitor tests on fabricated violations, so the monitor is shown to fail when it
  should.
- Mutation probe and experiment record.

## Relationships

Builds on [ADR-0001](0001-deterministic-event-loop.md), [ADR-0006](0006-virtual-network-model.md),
and [ADR-0007](0007-seeded-variability.md). Protocol source:
[Raft paper](https://raft.github.io/raft.pdf), Figure 2 and §5.2, §5.4.1.
[Invariants](../04-distributed-systems/raft-invariants.md)

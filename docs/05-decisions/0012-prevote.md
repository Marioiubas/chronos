---
title: "ADR-0012 — PreVote (v1.1)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# ADR-0012 — PreVote (v1.1)

## Context

The roadmap ended at v1.0. The owner chose PreVote as the next milestone
(2026-10-21) from the [backlog](../99-claude/backlog.md).

Two experiments measured the problem:
- **Disruptive rejoin.** In [EXP-0002](../06-experiments/EXP-0002-majority-partition.md),
  every majority-leader run (40/40) has a second leader term. The two cut-off
  nodes keep timing out and raising their term. After the heal, that higher term
  deposes a leader that was working the whole time, and the final terms reach
  5–8.
- **Churn under loss.** In [EXP-0011](../06-experiments/EXP-0011-loss-and-elections.md),
  with no crash or partition at all, lost heartbeats alone raise the mean leader
  terms from 1 to 3.93 at 300‰ loss.

Ongaro's dissertation (§9.6, p. 137) describes the remedy:

> In the Pre-Vote algorithm, a candidate only increments its term if it first
> learns from a majority of the cluster that they would be willing to grant the
> candidate their votes (if the candidate's log is sufficiently up-to-date, and
> the voters have not received heartbeats from a valid leader for at least a
> baseline election timeout).

It adds that a rejoining server "still won't be able to increment its term,
since the other servers will have been receiving regular heartbeats from the
leader. Once the server receives a heartbeat from the leader itself, it will
return to the follower state (in the same term)."

The dissertation gives the rule, not a message format. The message details below
are this project's choices.

## Decision

### Opt-in, so one build can show before and after

1. **`RaftConfig` gains `preVote` (default off).** The existing three-argument
   constructor means "off". With it off, behavior is unchanged, and so is every
   existing golden master and dataset. Every node of a `RaftCluster` shares one
   configuration; mixed clusters are not modeled.

### The pre-vote phase

2. **A new role, `PRE_CANDIDATE`.** When the election timer fires on a non-leader
   with PreVote on, the node:
   - keeps its term and its vote (both durable, both unchanged);
   - forgets the known leader;
   - counts its own pre-vote;
   - sends `PreVote(term = currentTerm + 1, lastLogIndex, lastLogTerm)` to every
     peer;
   - restarts its election timer.

   With a majority of pre-votes, it starts the normal election exactly as
   before: increment the term, vote for itself, send `RequestVote`. If the timer
   fires again first, whether the node is still a pre-candidate or a candidate
   whose election split, it starts a new pre-vote round.
3. **The voter's rule.** A node grants a pre-vote only if all three hold:
   - the proposed term is greater than its current term;
   - the candidate's log is at least as up-to-date as its own (the same
     comparison as `RequestVote`);
   - it is not a leader, and it has not accepted an `AppendEntries` from a
     leader within the minimum election timeout (the "baseline election
     timeout" of the quote).

   **Answering changes nothing:** not the term, not the vote, not the election
   timer. A pre-vote is a prediction, not a promise. A node may grant pre-votes
   to several pre-candidates, so pre-votes cannot split.
4. **Replies.** `PreVoteReply(term, granted)`:
   - a grant echoes the proposed term;
   - a refusal carries the voter's current term.

   A pre-candidate counts a grant only while it is a pre-candidate and only for
   its current proposal (`currentTerm + 1`).
5. **Which terms count as real.** The rule "a message with a higher term makes
   you adopt it and follow" applies to every message except a `PreVote` and a
   granted `PreVoteReply`, because their terms are proposals that nobody holds
   yet. A refusal from a node with a higher term therefore updates the
   pre-candidate, as any other message would.
6. **Leader contact is volatile.** The tick of the last accepted `AppendEntries`
   is not kept on disk; recovery resets it. A recovered node has heard from no
   leader, so it may grant.
7. **A pre-candidate that hears from its term's leader** (an `AppendEntries` of
   its own term) becomes a follower in the same term, as a candidate does.

### Monitoring

8. **A new trace check:** entering `PRE_CANDIDATE` never changes a node's term.
   An observation with that role must have the same term as the node's previous
   observation. The existing checks (one leader per term, monotonic terms, one
   vote per term, leaders with majorities, and the log checks) are unchanged:
   PreVote must pass them as it is.

### How PreVote is reached

9. **Command line:**
   - `raft`, `replicate`, `partition …`, and `lab` accept `prevote=on|off`
     (default off); `flood` rejects it;
   - a trace's scenario name ends in `-prevote` when PreVote is on, so traces
     with and without it cannot be mistaken for each other.
10. **Lab scripts** (`chronos-lab/1`) get an optional header field
    `prevote=on|off`. A missing field means off, so every existing script keeps
    its meaning and its exact text. `format()` writes the field only when it is
    on.
11. **Experiments:** the scenario catalog adds `raft-prevote`,
    `replicate-prevote`, `partition-minority-leader-prevote`, and
    `partition-majority-leader-prevote`. A `script:PATH` scenario uses its
    header's setting.
12. **Laboratory:** pre-candidates get their own status and color, and
    `PreVote` messages are drawn as vote traffic.

### Evidence

13. **Two pre-registered experiments.** Their plans and hypotheses are committed
    before any run:
    - **EXP-0013** repeats EXP-0002 with and without PreVote;
    - **EXP-0014** repeats EXP-0011 with and without PreVote.

## Alternatives

- **The lease rule alone** (§4.2.3: ignore `RequestVote` within the minimum
  election timeout of hearing from a leader). It protects voters, but the cut-off
  minority still inflates its term. The dissertation notes that the higher term
  also spreads through `AppendEntries` responses, so the leader is still
  deposed.
- **CheckQuorum** (a leader steps down when it loses contact with a majority).
  This solves a different problem: a stale leader on a minority side. It could
  be combined with PreVote later; it is not needed to stop the rejoin.
- **Pre-candidacy as a flag on a follower.** This is smaller, but the phase would
  be invisible in `RaftState`, the trace, and the window, and the monitor could
  not see it.
- **PreVote always on.** This would change every golden master and make
  EXP-0002 and EXP-0011 unrepeatable. Opt-in lets one build run both arms of an
  experiment.
- **A new script schema (`chronos-lab/2`).** A required field would be cleaner
  in the abstract, but it would invalidate every existing script and fixture for
  one boolean.

## Consequences

- The sealed `RaftMessage` set grows to six and `Role` to four. Every exhaustive
  `switch` over them stops compiling until it handles the new cases, which is
  how the compiler finds the read model, the canvas, and the node itself.
- **Cost:**
  - Each election takes one more round trip (two latencies).
  - Two pre-candidates can both pass and still split the real vote.
  - Granting a pre-vote does not reset the voter's timer, so a node may time
    out while another node's pre-vote round is still in flight.

  EXP-0014 measures the cost instead of assuming it.
- **Safety:** real votes, terms, and logs follow exactly the same rules as
  before. PreVote only decides *whether* a node starts an election. It does not
  change what an election is.
- **Not addressed:** asymmetric partitions, CheckQuorum, leadership transfer,
  and membership change (where the dissertation shows PreVote alone is not
  enough).

## Validation

- **Scripted-peer tests, one per rule:**
  - becoming a pre-candidate keeps the term and the vote;
  - a majority of grants starts the real election;
  - the voter's three conditions, each refused on its own;
  - answering changes nothing;
  - a refusal with a higher term makes the pre-candidate adopt it;
  - stale and duplicate grants are ignored;
  - an `AppendEntries` returns a pre-candidate to follower;
  - recovery resets leader contact;
  - a split election restarts with a pre-vote.
- **Monitor:** a fabricated trace where a pre-candidate changes its term is
  reported, and real PreVote runs report nothing.
- **Cluster:**
  - in EXP-0002's majority-leader scenario with PreVote, the term-1 leader is
    never deposed;
  - in the minority-leader scenario, the minority still cannot commit.
- **Packaged:** the existing fixtures are unchanged, plus a new golden master
  for `partition majority-leader prevote=on`.
- **A mutation probe** over the PreVote code, and the two experiments.

## Relationships

Builds on [ADR-0008](0008-timers-and-raft-elections.md),
[ADR-0009](0009-replication-recovery-partitions.md), and
[ADR-0011](0011-experiment-runner.md). Source:
[Ongaro, *Consensus: Bridging Theory and Practice*, 2014](../08-research/sources.md),
§9.6 and §4.2.3.

## Implementation notes (2026-10-21)

The decision stands. Details the code (`bf9bb8a`, `9cc451e`, `3053ad2`) adds:

- **A pre-candidate that grants a real vote** (to a candidate of its own term)
  returns to follower, as granting a vote already resets a follower's timer. It
  now backs that candidate, and continuing its own pre-vote could depose the
  very election it voted in.
- **One vote set for both phases.** `votesReceived` holds pre-votes while the
  node is a pre-candidate and real votes while it is a candidate; each phase
  clears it. Grants are counted only in the matching role and for the matching
  term, so a late pre-vote grant can never count as a vote.
- **The liveness cost appeared before the experiments**, in a cluster test: in
  one minority-leader seed, the three-node side split its votes until after the
  heal. That test now asserts safety in every seed and records the leaderless
  seed exactly. It does not assert liveness.
- **The partition scenario waits for a leader.** EXP-0013's first attempt found
  a run (PreVote, 50‰ loss, seed 14) with no leader at t=80. The scenario now
  starts its schedule at the first tick with a leader and reports the wait as
  `delay=N`. Runs with a leader at t=80, including every run without PreVote,
  are unchanged.
- **Chart labels:** long scenario names (the `-prevote` twins) are wrapped, not
  cut off. Jitter and loss sit on their own lines, and the chart's bottom margin
  grows to fit.
- **Results:**
  - [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md): the disruptive
    rejoin is gone in 40/40 runs. The three-node side was leaderless when its
    command arrived in 7/40 runs against 4/40.
  - [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md): no leader was
    deposed at any loss level, and the first leader came +4 ticks later without
    loss.

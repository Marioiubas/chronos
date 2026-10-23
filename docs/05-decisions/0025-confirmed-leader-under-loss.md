---
title: "ADR-0025 — Availability under message loss: a confirmed leader (v1.14)"
type: adr
status: accepted
created: 2026-10-23
updated: 2026-10-23
tags: [chronos]
---

# ADR-0025 — Availability under message loss: a confirmed leader (v1.14)

## Context

The third of the six milestones the owner chose after v1.11 ("okay go ahead
1-6 in order"): availability under loss in the timeline's `available` series.

Since v1.3 a timeline samples, at the end of every tick, whether some up
leader "could commit now" ([ADR-0014](0014-time-series-metrics.md)): it can
reach a majority of its membership on its side of the partition, and none of
them has a higher term. Reaching is decided by partitions only. A leader whose
every message is lost still counts as available. EXP-0018 states the limit:
"`available` uses partitions, not message loss. With no partition here, it
means 'an up leader with the highest term among up nodes', even while its
messages are being lost." With PreVote it found an available leader at every
tick after the first at every loss level, up to 300‰. That result says no
leader was deposed; it does not say the leader could have committed anything.

Ongaro's dissertation (the copy read for ADR-0016):
- §3.9, p. 27: "availability (the ability of the system to respond to clients
  in a timely manner) must inevitably depend on timing"; p. 28: a leader must
  "reliably send the heartbeat messages required to keep followers from
  starting elections", and "when the leader crashes, the system will be
  unavailable for roughly the election timeout".
- §6.2, p. 69 (CheckQuorum, [ADR-0013](0013-checkquorum.md)): "a leader in Raft
  steps down if an election timeout elapses without a successful round of
  heartbeats to a majority of its cluster".
- §6.4, p. 73 (ReadIndex, [ADR-0018](0018-read-only-queries.md)): the leader
  "issues a new round of heartbeats and waits for their acknowledgments from a
  majority of the cluster" to make sure it has not been superseded.

The trace already records every delivery (`Delivered`, with the message) and
every loss (`Dropped`). The timeline replays only observations and faults.

## Decision

### A new series, `confirmed`

1. **`confirmed`:** 1 at the end of a tick when the available leader (as
   `available` defines it) has heard, within the last *window* ticks (the
   tick itself and the window − 1 before it), from enough members of its
   membership that with itself they are a majority of it; else 0.
   - **Heard from a member:** a message from that member delivered to the
     leader in the leader's current term that shows it accepts the leader: an
     `AppendReply` (success or refusal, as CheckQuorum counts them, ADR-0013
     item 2), or a granted `VoteReply` (its election). Replies to
     `InstallSnapshot` are `AppendReply`s.
   - **The window** is the cluster's minimum election timeout: the window of
     CheckQuorum's check, PreVote's lease rule, and the vote lease: the time
     CheckQuorum gives a leader to hear from a majority.
   - `confirmed` is never above `available`. Without loss, with the
     heartbeat interval well under the window, the two are equal.
2. **Sliding, not fixed, windows.** CheckQuorum checks at fixed times, so a
   leader may lead for up to two windows after its last confirmation. The
   series looks back from every tick. The difference between the two is
   itself a measurement: how long a leader leads unconfirmed before
   CheckQuorum notices.

### A time metric, only where asked for

3. **`unconfirmed_ticks`:** ticks with `confirmed` = 0, from the first
   confirmed tick to the end; missing if no tick was confirmed. It is the
   counterpart of `unavailable_ticks` (ADR-0014).
4. **Only in plans that name `series confirmed`.** The timeline table and the
   timeline summary gain the column only then. Every committed timeline
   table (EXP-0017, 0018, 0019, 0021, …) has the columns it had, and
   `available` is unchanged, so every committed dataset regenerates byte for
   byte.

### Where the window comes from

5. **`RaftCluster.config()`** returns the configuration its servers were
   built with; `Timeline.of(run)` takes the window from it. The trace-based
   `Timeline.of` overloads take the window as an argument.

### Out of scope

6. No change to Raft, the network, the trace, or the laboratory, so every
   fixture is unchanged. No demo: the experiment reuses EXP-0018's four
   scripts. The membership a leader is confirmed by is its own, as for
   `available` ([ADR-0021](0021-membership-changes.md)).

### The experiment

7. **EXP-0029, pre-registered:** EXP-0018's four configurations (neither,
   PreVote, CheckQuorum, both) at 0, 50, 100, 200, and 300‰ loss, with
   `series available` and `series confirmed`, on held-out seeds 101–200;
   hypotheses formed on development seeds 1–100.

## Alternatives

- **Change `available` itself.** It would answer the question in place, but
  change every committed timeline and series dataset. A separate series keeps
  them and lets the two be compared run by run.
- **Count only `AppendReply`s.** A new leader would be unconfirmed for a round
  trip after every election, which is noise rather than unavailability; the
  votes it won are as good a confirmation.
- **CheckQuorum's own state as the series.** It exists only with CheckQuorum
  on, and moves in fixed windows.
- **Client-observed availability** (commands that complete). It needs a
  client load, and the answer would depend on the client's retry policy.
- **A per-link delivery ratio.** More data, less meaning: a leader can lose
  most messages to one follower and still be confirmed by the others.

## Consequences

- `experiment`: `Series.CONFIRMED`, `TimeMetric.UNCONFIRMED_TICKS` (only for
  plans that ask), the timeline's replay of deliveries.
- `consensus`: `RaftCluster.config()`.
- **Limits:**
  - "heard" means a reply arrived, not that a command could commit: a leader
    whose replies arrive but whose log does not match is confirmed;
  - the window is fixed per cluster;
  - a reply counts when it arrives, whatever it answers: a reply to an
    `AppendEntries` sent long ago counts as fresh.

## Validation

- Hand-built traces: a reply inside and outside the window, a refusal, a
  vote, a reply from an earlier term, from a non-member, and from a
  partitioned side; `confirmed` ≤ `available` at every tick.
- The control: without loss, `confirmed` equals `available` in every run of
  EXP-0018's plan.
- Every committed dataset regenerates unchanged.
- A mutation probe and the pre-registered experiment.

## Relationships

Extends [ADR-0014](0014-time-series-metrics.md) (series and time metrics),
using [ADR-0013](0013-checkquorum.md)'s notion of hearing from a follower.
Sources: Ongaro 2014, §3.9 (pp. 27–28), §6.2 (p. 69), §6.4 (p. 73).

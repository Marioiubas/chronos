---
title: "ADR-0031 — Availability with client load: commands that commit (v1.20)"
type: adr
status: accepted
created: 2026-10-24
updated: 2026-10-24
tags: [chronos]
---

# ADR-0031 — Availability with client load: commands that commit (v1.20)

## Context

The third of the eleven milestones the owner chose after v1.17 ("okay go ahead
with candidates 1-11 in order"): availability with client load, the
`confirmed` series beside commands that actually commit.

Two measures of availability exist, each with a stated limit, and one experiment:
- `available` ([ADR-0014](0014-time-series-metrics.md)): an up leader that could
  commit, by partitions and terms. Its limit: "it says a command *could* commit,
  not that one did".
- `confirmed` ([ADR-0025](0025-confirmed-leader-under-loss.md)): the available
  leader heard, within the minimum election timeout, from a majority. Its limit:
  "'heard' means a reply arrived, not that a command could commit". It rejected
  client-observed availability because "it needs a client load, and the answer
  would depend on the client's retry policy".
- [EXP-0029](../06-experiments/EXP-0029-confirmed-under-loss.md) measured
  `confirmed` on elections-only runs: "these runs have no client load, so nothing
  was waiting to commit". The open question it left (the status note, v1.14's
  "Not yet"; until v1.20 also the EXP-0029 row of the
  [open questions](../08-research/open-questions.md)): "the same measure with
  client load, where a confirmed leader may still fail to commit".

Ongaro's dissertation (the copy read for ADR-0016), §3.9, p. 27: "availability
(the ability of the system to respond to clients in a timely manner) must
inevitably depend on timing". A client is answered only once its command
commits.

What the code already gives:
- **The commit rule** ([ADR-0009](0009-replication-recovery-partitions.md), item
  8; Raft §5.4.2): a leader advances its commit index only to an entry of its
  current term stored on a majority, and earlier entries commit underneath it; on
  election it appends a no-op. It applies what it commits at once, and followers
  learn the index later, so a leader's apply of an entry of its own term is its
  commit of that entry.
- **The trace** records every `EntryApplied`, with the entry's term and command.
- **Load:** no demo keeps writing to the end of a run (the pipeline demo's 16
  writes commit by about t=75). A lab script can hand a client writes
  ([ADR-0022](0022-client-features.md)), and plans replay scripts with each
  run's seed and conditions ([ADR-0011](0011-experiment-runner.md)).

## Decision

### A series, `committing`

1. **`committing`:** 1 at the end of a tick when the available leader (as
   `available` defines it) has, within the last *window* ticks (the tick itself and
   the window − 1 before it), applied a client command of its own current term;
   else 0.
   - **A client command** is any entry but a no-op, a configuration entry, a
     registration, or a keep-alive, whether a client sent it or a scenario handed
     it to the leader. A duplicate a session ignores, and a request of an expired
     session, count: the entry committed
     ([ADR-0016](0016-client-retries-and-deduplication.md),
     [ADR-0023](0023-session-expiry.md)).
   - **Of its own term:** a leader applies an entry of its term exactly when it
     commits it. Earlier-term entries it applies underneath its first commit are
     not counted, so a new leader is not "committing" before a write of its own
     commits.
   - **The window** is the cluster's minimum election timeout, as for
     `confirmed`, so the two compare tick by tick.
   - What the leader committed is forgotten on a new term and on a crash, as what
     it heard is for `confirmed`.
2. **How the three series relate.**
   - `committing` ≤ `available` and `confirmed` ≤ `available` at every tick, by
     definition.
   - `committing` implies `confirmed` when the committed entry was appended within
     the window and the leader's membership has not changed since the commit:
     every member of the majority that stored it replied after it was appended.
     Not in general: a commit can rest on a reply older than the window, so a
     leader can be committing for a few ticks while unconfirmed; and after a
     membership change the old majority may not be a majority of the new one.
   - `confirmed` does not imply `committing`: without load never, and under load
     what [EXP-0035](../06-experiments/EXP-0035-commands-that-commit.md) measures.

### Time metrics, only where asked for

3. **`stalled_ticks`:** ticks with `committing` = 0, from the first committing tick
   to the end; missing if no tick was committing. The counterpart of
   `unconfirmed_ticks`. It counts from its own first tick, so a run whose first
   commit comes long after its first confirmed tick can have fewer stalled than
   unconfirmed ticks.
4. **`longest_stall`:** the most consecutive such ticks; missing likewise. A stall
   of s ticks is a gap of s + window ticks between commits.
5. **Only in plans that name `series committing`,** after `unconfirmed_ticks` when
   both are named. Every committed timeline table keeps its columns, and every
   committed dataset regenerates byte for byte.

### Load as data

6. **Writers in lab scripts:** `writes-every-10.script` and
   `writes-every-5.script` in `docs/06-experiments/data`, each also with PreVote,
   CheckQuorum, and both: EXP-0029's elections-only setup (five servers, latency
   2, timeouts 20–40, heartbeat 8, to t=400) with one client, n6, handed `x=1`,
   `x=2`, … every 10 ticks from t=10 to t=390 (every 5 from t=5 to t=395). It is the
   laboratory's client, `ClientPolicy.of(EXACTLY_ONCE, 1, 40).withWindow(W)`: a
   write is retried with its number after the maximum election timeout (40 ticks)
   at the next server, or at once at the server a refusal names. Its window W is
   the number of writes (39 or 79), so it never holds a write back for a free
   slot: each is sent the tick it is handed over, to its guess at the leader. A
   write unanswered after 40 ticks moves the guess to the next server
   ([ADR-0016](0016-client-retries-and-deduplication.md)), and a script's action
   runs after the events of its tick. So a write handed over at the tick an
   earlier one times out goes first to a follower, which refuses it with the
   leader's name. A copy of a write whose answer was lost is appended again and
   counts as a commit.
7. **No change** to Raft, the client, the network, the trace, the laboratory, or
   the demos. A timeline fixture joins `verify`.

### The experiment

8. **EXP-0035, pre-registered:** EXP-0029's four scripts and the four writers every
   10 ticks at 0, 50, 100, 200, and 300‰ (4000 runs), and the four writers every
   5 ticks (2000 runs), with `series available`, `confirmed`, and `committing`, on
   held-out seeds 101–200; hypotheses formed on development seeds 1–100.

## Alternatives

- **Acknowledged writes** (the client's completions): a commit whose reply is lost
  would count as a stall, so the measure would depend on reply loss and the
  client's retry policy.
- **The first application of an index anywhere:** it keeps the series at 1 for a
  window after the leader crashed, and counts a commit by a leader that is no
  longer available.
- **Every entry the leader applies:** every election's no-op, and the old
  leader's entries a new leader commits underneath it, would make a cluster with
  no new write "committing".
- **A series of writes held at the leader:** it would tell writes that never
  reached the leader from writes that reached it and did not commit. It needs a
  round-trip threshold that depends on the latency; left open.
- **Writes handed straight to the leader** (as the replicate demo does): no
  client path, which is part of whether commands commit; a new scenario class.
- **A plan directive or a demo for load:** code for what a script can say.
- **A writer with a window of 1 or 4:** one lost write holds every later one for
  the retry timeout; the client's slots, not the cluster, would set the stalls.
- **Varying clock drift** ([ADR-0029](0029-clocks-continued.md)): the window is in
  true ticks, and drift would act only through the servers' timers; EXP-0035 keeps
  EXP-0029's conditions so that its control is exact.

## Consequences

- `experiment`: `Series.COMMITTING`, `TimeMetric.STALLED_TICKS` and
  `LONGEST_STALL` (only for plans that ask), and the timeline's replay of each
  node's last commit.
- `docs/06-experiments/data`: eight writer scripts.
- **Limits:**
  - `committing` measures the cluster and its load together: with a write every k
    ticks, a confirmed leader goes a whole window without a commit when every write
    of the window is lost on its way, about p^(window/k) of the time at loss p;
    without load the series is 0;
  - the client's retry rule shapes the load: about 1 − (1 − p)² of the writes are
    handed over just after a timeout and reach the leader through a refusal, 4
    ticks later and only if three messages arrive, and about p(1 − p) of the
    commits are copies of writes whose answer was lost (development: about 35%
    and 50% of the writes at 200 and 300‰, and 15–20% of the commits at
    200–300‰);
  - a leader can be committing for a few ticks while unconfirmed;
  - one cluster size, one timing, jitter 0, loss up to 300‰, no clock drift;
  - the window is fixed per cluster, and the series tables sample every 10 ticks.

## Validation

- Hand-built traces: a commit inside and outside the window; a no-op, a
  configuration entry, a registration, a keep-alive, and an earlier-term entry
  that do not count; a follower's apply; a new term, a crash, and a partition; a
  commit that outlasts its replies; the stall counts.
- Runs with a writer: `committing` and `confirmed` never above `available`;
  without loss, committing from the first commit to the end.
- The coupling the series reads: at the end of every tick of writer runs at 300‰
  (all four configurations, and with snapshots and a crashed leader), every up
  server has applied exactly its commit index.
- The writers at their own seed 0 without loss: committing from t=36 (every 10
  ticks) and t=31 (every 5) to t=400; at seed 45 and 300‰, committing but not
  confirmed at t=109 only (t=108–110).
- A timeline fixture; every committed dataset regenerates unchanged; EXP-0029's
  rows reproduced inside EXP-0035.
- A mutation probe and the pre-registered experiment.

## Relationships

Extends [ADR-0014](0014-time-series-metrics.md) and
[ADR-0025](0025-confirmed-leader-under-loss.md) (series and time metrics), using
[ADR-0009](0009-replication-recovery-partitions.md)'s commit rule and the clients
of [ADR-0016](0016-client-retries-and-deduplication.md) and
[ADR-0022](0022-client-features.md). Sources: Ongaro 2014, §3.9 (p. 27).

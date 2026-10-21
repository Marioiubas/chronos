---
title: "EXP-0024 — Snapshots for a server that recovers far behind"
type: experiment
status: verified
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0024 — Snapshots for a server that recovers far behind

## Question and hypothesis

What does log compaction ([ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md);
Ongaro 2014, chapter 5) change when a server comes back far behind? How short do
the logs stay, how many log entries does the leader stop sending, and when does
it have to send a snapshot instead? The dissertation argues for snapshots from
space and restart time; it gives no numbers for a setting like this one, and
Chronos has no byte sizes, so entries carried stand in for bandwidth.

**Scenario:** the `catch-up` demo. Five servers, a writer client on n6, latency
2, the demos' timing (election timeout 20–40, heartbeat 8), and a 20-tick
client timeout:
- the writer is handed a write every 10 ticks from t=40, cycling over four keys
  (`a=1`, `b=2`, `c=3`, `d=4`, `a=5`, …, `d=36`): 36 writes;
- at t=60, or the first tick after with a leader (call it `M`), the server
  after the leader is crashed;
- it recovers at `M+240`, and the run ends at `M+380`.

Five arms, all without PreVote and CheckQuorum: snapshot thresholds `T` = 0
(never), 4, 8, 16, and 32, given by the plan's `cluster` lines.

**Mechanisms, derived from the rules before registration.** Each message takes
2 ticks, or 2–3 with jitter 1. Call the crashed server C.
- **Without loss there is one leader and one no-op.** Heartbeats (8) are well
  inside the minimum timeout (20), and C's first message after recovering, an
  `AppendEntries` or an `InstallSnapshot`, counts as leader contact. A write
  takes 8 ticks from hand-in to reply at jitter 0 (8–12 at jitter 1), and the
  client's timeout is 20, so nothing is retried. So the log ends with 37
  entries: the no-op and 36 writes.
- **The schedule at jitter 0 when `M` = 60** (that is, `first_leader_tick` ≤
  60): write `k` is handed at 30 + 10k, reaches the leader 2 ticks later, and
  commits at 36 + 10k as index `k+1`. C recovers at t=300, when the leader has
  committed index 27. Index 32 commits at t=346.
- **C's next index stays where it was** while C is down: the leader moves it
  only on a reply. So it is at most 4, and every message to C during the
  outage carries entries from there: up to 16 (the batch limit), once the log
  is that long.
- **A leader compacts at multiples of `T`** at jitter 0: it applies one index at
  a time. Once it compacts at or above C's next index, every later message to C
  is an `InstallSnapshot` instead, until C answers one. The first compaction is
  at index `T`, at t=36 + 10(`T`−1).
  - `T` = 32: at t=346, after C has caught up. **No snapshot is ever sent**, and
    every message is the same as with `T` = 0.
  - `T` = 16: from t=186. `T` = 8: from t=106. `T` = 4: from t=66.
  - So the number of `InstallSnapshot`s sent grows as `T` shrinks.
- **C installs the leader's latest snapshot at recovery:**
  - `T` = 8 or 16: the leader's snapshot is at 24 or 16, and its next
    compaction (at 32, t=346) comes after C has caught up, so **exactly one
    install**.
  - `T` = 4: the leader compacts at 24 (t=266) and at 28 (t=306), while C is
    catching up from t=301. If the leader compacts at 28 before C's reply that
    moves its next index past 28 arrives, the next message to C is another
    snapshot. So **one or two installs**.
- **No live follower is ever sent a snapshot at jitter 0:** all followers'
  replies arrive in the same tick, and the leader sends nothing to the third
  between the reply that commits (and compacts) and the third's reply. With
  jitter 1 a follower one reply behind can be sent one (exploratory below).
- **Entries carried.** Snapshots replace messages to C that would carry up to
  16 entries each, during the outage and after it. Messages to live followers
  are the same, up to small timing differences. So `entries_sent` falls,
  most with small `T`.
- **Logs stay below `T`.** In a converged run every server has applied its
  whole log, and compacts as soon as it has applied `T` entries past its
  snapshot. So no log keeps `T` or more entries at the end.
- **A snapshot is never restored** in this scenario. Only C recovers, and it
  has applied at most three entries before its crash, fewer than any `T` here.
- **Loss branches the story:** leader changes (more no-ops, retried writes,
  compactions at other indexes), lost snapshots resent with the next
  heartbeat, and runs that end with work in flight.

Hypotheses, committed before any run:

- **H0 (safety):** `violations` is 0 in all 1500 runs, with the snapshot rules
  of the monitor (taken at the applied index, the term of the applied entry,
  apply order and exactly-once across a snapshot, final logs with offsets).
- **H1 (bounded logs, same service):** without loss (jitter 0 and 1, 1000
  runs), every run converges and completes all 36 writes, `max_log` is 37 with
  `T` = 0, and `max_log` ≤ `T` − 1 otherwise. At jitter 1 the writer is nearly
  saturated (a write takes 8–12 ticks, and one is handed every 10), so this is
  the least certain part of H1.
- **H2 (a large threshold changes nothing on the wire):** at jitter 0, in every
  seed with `first_leader_tick` ≤ 60, the `T` = 32 run has the same `sent`,
  `delivered`, and `entries_sent` as the `T` = 0 run, and `snapshots_sent` and
  `snapshots_installed` are 0 in both.
- **H3 (one install catches up):** at jitter 0, in every seed with
  `first_leader_tick` ≤ 60, `snapshots_installed` is exactly 1 with `T` = 8 and
  `T` = 16, and 1 or 2 with `T` = 4.
- **H4 (fewer entries):** without loss, in every pair (same jitter and seed),
  `entries_sent` is lower with `T` = 4, 8, and 16 than with `T` = 0. The means
  per jitter are ordered `T` = 4 < 8 < 16 < 0.
- **H5 (more snapshots with a smaller threshold):** at jitter 0, in every seed
  with `first_leader_tick` ≤ 60, `snapshots_sent` is ordered `T` = 4 > 8 > 16 >
  0.

**Exploratory, with no prediction:**
- Snapshots sent to live followers at jitter 1, and installs above the jitter-0
  counts.
- Under loss: convergence, `max_log`, installs, and the entries saved, per
  threshold.
- How fast C catches up, from the `applied_spread` series (sampled every 10
  ticks, so only roughly).
- How many snapshots the servers take in all (`snapshots_taken`).

**Known before registration:**
- the unit tests:
  - the default seed (0) at jitter 0, with `T` = 0 and `T` = 8, checked by
    hand: 881 and 282 entries carried; logs of 37 and 5; 0 and 45 snapshots
    sent, all 45 to C from t=107 to t=302; one install, at index 24, at t=301;
  - thresholds 0, 1, and 8 in all four configurations, seeds 1–6, at jitter 0
    without loss (all converged, all writes completed) and at jitter 2 with
    100‰ (no violations);
  - three and seven servers;
- the packaged fixture `experiment-snapshots.plan` (seeds 1–2, `T` = 0 and 4,
  jitter 0 without loss and jitter 1 at 100‰). Its `catch-up` rows include, at
  `T` = 4 without loss, two installs in both seeds;
- development stress sweeps on seeds 1–30, thresholds 0, 1, 2, 3, and 5, every
  kind of demo, five to seven servers, up to 300‰. I looked at violations (none),
  convergence counts (close to the runs without snapshots), and the totals of
  snapshots taken and installed;
- a check that `report` accepts this plan, on seeds 1–2: all 30 runs were
  produced, and two charts were looked at (`entries_sent` with `T` = 8: means
  310.5, 322, and 266 per condition; and `applied_spread` with `T` = 8 at
  jitter 0).

None of these used seeds 101–200.

Counterexamples:
- H0: any violation.
- H1: a loss-free run that did not converge or complete 36 writes; a `max_log`
  other than 37 at `T` = 0, or at least `T` otherwise.
- H2: a qualifying seed with a difference in any of the five columns.
- H3: a qualifying seed with another number of installs.
- H4: a pair in which a compacting arm carries as many entries as `T` = 0 or
  more; means out of that order.
- H5: a qualifying seed out of that order.

## Method and controls

- Plan: [exp-0024.plan](data/exp-0024.plan). One scenario, five `cluster`
  lines (the demos' five servers and timing, `T` = 0, 4, 8, 16, 32), jitter 0
  and 1 without loss and jitter 1 at 100‰, seeds 101–200: 1500 runs.
- It measures clients and snapshots (`metrics clients`, `metrics snapshots`)
  and the `applied_spread` series, so the report also writes the timeline and
  series tables.
- The charts are drawn per cluster (ADR-0015), so each threshold has its own;
  comparisons across thresholds come from the tables.
- Pairing for H2–H5 uses the run table's identity columns: `snapshot`, jitter,
  loss, and seed. `first_leader_tick` comes from the same row.
- The plan and these hypotheses are committed and pushed before the first run.
  The run is from a clean worktree at that commit, and the datasets are
  committed separately.

## Results

Run at `47dc664` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18; 1500
runs in about 5 seconds. Datasets: `exp-0024-*.csv` (runs, summary, timeline,
timeline summary, series) in [data](data/), committed at `3cb9588`. All 30
charts were looked at.

| Hypothesis | Result |
|---|---|
| H0 safety | **Supported:** 0 violations in 1500 runs |
| H1 bounded logs, same service | **Supported:** all 1000 loss-free runs converged with 36 of 36 writes; `max_log` 37 at `T` = 0, 1 at `T` = 4, and 5 at `T` = 8, 16, and 32 |
| H2 a large threshold changes nothing on the wire | **Supported:** all 100 jitter-0 seeds qualified (first leader by t=37); `T` = 32 sent, delivered, and carried exactly what `T` = 0 did, with no snapshot |
| H3 one install catches up | **Supported:** one install in 100 of 100 seeds at `T` = 8 and 16; at `T` = 4, two in 87 and one in 13 |
| H4 fewer entries | **Supported:** no counterexample in 600 pairs; means ordered at both jitters (below) |
| H5 more snapshots with a smaller threshold | **Supported:** ordered in 100 of 100 seeds; means 55.0, 44.8, 26.8, and 0 |

**Entries carried (`entries_sent`), mean over 100 seeds, and the paired saving
against `T` = 0:**

| Condition | `T` = 0 | `T` = 4 | `T` = 8 | `T` = 16 | `T` = 32 |
|---|---|---|---|---|---|
| jitter 0, no loss | 896.5 | 264.0 (saves 621–640) | 297.7 (591–602) | 483.4 (399–418) | 896.5 (0) |
| jitter 1, no loss | 903.5 | 286.4 (573–679) | 319.5 (543–628) | 513.7 (349–423) | 903.3 (0–2) |
| jitter 1, 100‰ | 500.2 | 196.6 (90–567) | 251.6 (32–534) | 438.1 (0–341) | 500.2 (0–3) |

Without loss the compacting arms carry 29–57% of the entries. Most of the
saving is the outage: every message to C carried up to 16 entries without
snapshots, and an `InstallSnapshot` instead once the leader had compacted past
C's next index.

**Snapshots taken in all, jitter 0:** 38.1 (`T` = 4), 17 (8), 9 (16), and 5
(32): each live server's ⌊37/`T`⌋, plus what C took after its install.

**Exploratory answers:**
- **At jitter 1, followers one reply behind get snapshots.** Installs per run
  ranged 1–7 at `T` = 4 (one in 35 runs), 1–4 at `T` = 8 (one in 65), and 1–3
  at `T` = 16 (one in 75). At `T` = 32, 14 runs installed one or two, all at
  t=351–358, just after the compaction at 32: C had caught up long before.
  - In seed 108, the leader n3 compacted at 32 at t=349 while n2's reply
    acknowledging 32 was still in flight. Its heartbeat at t=350 had to be a
    snapshot, and n2, which had not yet learned that 32 was committed,
    installed it at t=352.
  - The recipients were followers that had never crashed in 11 of the 14 runs.
    In the other 3, C, long caught up, was one of them (with another follower
    in seed 194).
  - So a threshold reached while a follower is a few ticks behind costs a
    snapshot where an `AppendEntries` with zero to two entries would have done.
- **Under 100‰ loss:**
  - Only 24–26 of 100 runs per arm converged, and about 20.7 of 36 writes
    completed in every arm. Loss slows the nearly saturated writer, and the
    runs end with work in flight.
  - Paired by seed, `T` = 4 and `T` = 8 each converged in one run that `T` = 0
    did not, and failed in three that it did. These are too few to explain.
  - `max_log` stayed at or below `T` (`T` = 4, 8, 16); `T` = 0 averaged 24.5.
  - The saving shrank and varied much more: the compacting arms carried 39%,
    50%, and 88% of `T` = 0's entries (`T` = 4, 8, 16), and at `T` = 16 some
    pairs saved nothing.
- **Catch-up speed is not visible at this resolution.** The `applied_spread`
  series samples every 10 ticks. At jitter 0, every arm is back to its usual
  0–1 by t=310, ten ticks after C recovers. At jitter 1 the largest spread left
  at t=310 was 10 (`T` = 0), 4 (`T` = 4 and 8), 12 (`T` = 16), and 10 (`T` =
  32).

## Findings and limitations

- **The mechanisms held,** including the double install at `T` = 4: in 87 of
  100 seeds C installed the snapshot at 24 and then the one at 28, and in the
  other 13 only the one at 24.
- **The jitter-1 extra installs were predicted only as a possibility,** and the
  trace shows the mechanism. Their recipients were not only followers that had
  never crashed: in 3 of the 14 `T` = 32 runs C was among them, after it had
  caught up.
- **Entries carried include messages to a crashed server.** The leader keeps
  sending to C while it is down: in the hand-checked seed-0 run, 596 of `T` =
  0's 881 entries (68%) were sent to C between its crash and its recovery, and
  dropped.
  Snapshots, sent just as often, cost one message each but no entries in this
  model. Chronos has no message sizes, so a snapshot of four keys and one
  session costs the same as a heartbeat. With real sizes a snapshot can be far
  larger than the entries it replaces; this experiment says nothing about that
  tradeoff.
- **The charts are per threshold** and scale their own axes, so bar heights
  cannot be compared across charts; the tables above can.
- **One scenario,** one cluster size, latency 2, one writer, one crash. The
  restore path (a server starting from its own snapshot) never runs here; the
  unit tests and the development sweeps cover it.
- **Finite seeded runs are evidence, not proof.**
- **AI assistance:** design, code, plan, analysis, and this record were produced
  in a Claude Code session. The student has not yet explained them back.

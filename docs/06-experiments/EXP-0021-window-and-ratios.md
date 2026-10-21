---
title: "EXP-0021 — The window's length against the ratios"
type: experiment
status: planned
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0021 — The window's length against the ratios

## Question and hypothesis

EXP-0019 found that PreVote's and CheckQuorum's results under loss depend
strongly on the heartbeat. It changed one ratio, heartbeat to minimum timeout,
at one window (20–40 ticks) and one latency (2 ticks). Does a result depend on
the window's *length* in ticks, or only on *ratios* of the timing and the
latency to it? Plans can now set the latency
([ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md)).

**Scenarios:** EXP-0019's four elections-only scripts (no faults, no commands,
only message loss): plain, PreVote, CheckQuorum, and both. Five clusters, all
of five nodes:

| Cluster | Timeouts | Heartbeat | Latency | Run length | Differs from C in |
|---|---|---|---|---|---|
| **C** | 20–40 | 8 | 2 | 400 | — (EXP-0019's control) |
| **L** | 20–40 | 8 | 4 | 400 | latency doubled |
| **D** | 40–80 | 16 | 4 | 800 | every length doubled |
| **S** | 40–80 | 16 | 2 | 800 | every length doubled but the latency |
| **W** | 40–80 | 8 | 2 | 800 | the window doubled at the same heartbeat and latency |

The doubled clusters run twice as long, so every cluster's run spans 20 minimum
timeouts. Two plans, because a plan crosses every scenario with every cluster:
- [exp-0021-short.plan](data/exp-0021-short.plan): the 400-tick scripts on C
  and L;
- [exp-0021-long.plan](data/exp-0021-long.plan): the same scripts with an end
  at t=800 (`elections-long*.script`) on D, S, and W.

**Mechanisms, derived before registration.** Assume independent loss `p` on
every message and no jitter.
- **Only ratios set a run's course.** A run's events are timer expiries and
  message deliveries, all set by the four lengths. Doubling every length
  doubles every event's tick, so D over 800 ticks is C over 400 in a time unit
  of two ticks. Two details break the symmetry, slightly:
  - timeouts are drawn from the 41 integers 40–80, not from 2 × (20…40), so a
    seed gives D different timeouts than C;
  - ties between events at the same tick fall differently.

  So D should match C in distribution: equal leader terms, and time measures
  doubled. Not run by run.
- **Latency delays every election.** Before the first leader no heartbeat is
  sent, so a seed's first timeouts are the same on C and L. A vote needs a
  request and a reply, so each round of an election takes `2 × latency` ticks:
  2 rounds with PreVote (pre-vote, then vote), 1 without. More latency also
  leaves a wider gap in which a second follower times out before the first
  candidate's request arrives, which splits votes.
- **Latency does not change CheckQuorum's count.** A leader with CheckQuorum
  counts replies within each minimum timeout. A peer replies to each heartbeat,
  one round trip later. In a run of windows, latency shifts every reply by the
  same amount, so the number of replies per window stays about
  `timeout / heartbeat`, whatever the latency. So does the chance that a peer is
  silent through a window (EXP-0016's `q`).
- **The heartbeat ratio is what EXP-0019 varied.** W sends 5 heartbeats per
  minimum timeout, as EXP-0019's heartbeat 4 did; S and C send 2.5. EXP-0019
  found that heartbeat 4 left one leader per run with PreVote and CheckQuorum
  (90 runs), and 1.17 leader terms without options at 300‰.

Hypotheses, committed before any run:

- **H0 (controls):**
  - (a) C is EXP-0019's control cluster with `latency=2`. Its rows for seeds
    1–30, with the `latency` column removed, equal EXP-0019's rows of five
    nodes with heartbeat 8 at 200‰ and 300‰ (240 run rows and 240 timeline
    rows).
  - (b) W and S differ only in the heartbeat, which plays no part before the
    first leader. Their `first_leader_tick` is equal in each of the 400 pairs
    of runs with the same arm, seed, and loss.
- **H1 (safety):** `violations` is 0 in all 2000 runs.
- **H2 (only ratios matter: D against C):** for the plain arm and the arm with
  PreVote and CheckQuorum, at 200‰ and 300‰:
  - D's mean `leader_terms` lies within the tolerance below of C's;
  - half of D's mean `unavailable_ticks` lies within the tolerance of C's mean;
  - half of D's mean `first_leader_tick` lies within the tolerance of C's, for
    the plain arm and the PreVote arm.

  The tolerance is three standard errors of a difference of two means of 50
  runs, `3 × SD × √(2/50)`. SD is the standard deviation in EXP-0019's control
  group (30 seeds), the same for both clusters if the mechanism holds:

  | Loss | Arm | `leader_terms` | `unavailable_ticks` | `first_leader_tick` |
  |---|---|---|---|---|
  | 200‰ | Plain | 0.61 | 10.61 | 9.37 |
  | 200‰ | PreVote | — | — | 8.31 |
  | 200‰ | PreVote + CheckQuorum | 0.15 | 7.56 | — |
  | 300‰ | Plain | 0.86 | 23.40 | 17.90 |
  | 300‰ | PreVote | — | — | 18.46 |
  | 300‰ | PreVote + CheckQuorum | 0.30 | 21.14 | — |

  These are 12 comparisons. If D and C have the same distributions, about 3% of
  experiments like this one would fail one of them by chance.
- **H3 (latency delays the first leader):** the mean `first_leader_tick` is
  higher with latency 4 than with 2, for each of the four arms at both loss
  levels, in both pairs: L against C, and D against S.
- **H4 (the ratio, not the window: W against S):** at 200‰ and 300‰:
  - the plain arm's mean `leader_terms` and mean `unavailable_ticks` are both
    lower on W than on S;
  - with PreVote and CheckQuorum, W's mean `leader_terms` is at most 1.10 (at
    most 5 extra leader terms in 50 runs).
- **H5 (CheckQuorum ignores latency):** the mean `leader_terms` with PreVote and
  CheckQuorum differs by at most H2's tolerance (0.15 at 200‰, 0.30 at 300‰)
  between L and C, and between D and S.

**Exploratory, with no prediction:**
- S against C: every length doubled but the latency, which is then half as
  large relative to the window. By H2 and H3, S should behave like C with
  latency 1.
- W against EXP-0019's heartbeat 4: the same heartbeat ratio, at half the
  relative latency.
- Unavailable ticks under latency (L against C): longer elections, but no more
  of them?
- `stale_ticks` and `final_term` on every cluster.

**Known before registration:**
- EXP-0019's datasets, including the spread its tolerances come from above.
- The unit tests: latency on small test clusters; every demo on five nodes
  with latency 4 without loss; five demos on seven nodes with latency 3, and the
  lab script on four nodes with latency 5, at 100‰ with jitter 1.
- The client demo at latencies 1–3, seeds 1–6, no loss: with latency 1 the
  crashed leader answers before it crashes (`theCrashRuleNeedsTwoTicksOfLatency`).
- The packaged fixture `experiment-latency.plan`: 24 runs of `raft-checkquorum`,
  `client-exactly-once`, and the lab-session script on five nodes (20–40,
  heartbeat 8, latency 1) and seven nodes (40–80, heartbeat 16, latency 4), at
  0 and 50‰.
- A check during development: `raft-checkquorum` and the lab-session script on
  five nodes with latency 1, 2, and 3, seeds 1–2, no loss. The first leader
  came at 22 + 2 × latency for seed 1 and 26 + 2 × latency for seed 2.

None of them ran an elections-only script or a loss above 100‰.

Counterexamples:
- H0: any differing control row, or any pair of W and S runs with different
  first leader ticks.
- H1: any violation.
- H2: any of the 12 differences beyond its tolerance.
- H3: a mean at latency 4 equal to or below the mean at latency 2, in any of
  the 16 comparisons.
- H4: a mean on W equal to or above the mean on S, for either measure at either
  level; or a mean above 1.10 with PreVote and CheckQuorum on W.
- H5: a difference beyond the tolerance in any of the 4 comparisons.

## Method and controls

- Plans: [exp-0021-short.plan](data/exp-0021-short.plan) (4 scripts × 2
  clusters × 2 loss levels × 50 seeds: 800 runs) and
  [exp-0021-long.plan](data/exp-0021-long.plan) (4 scripts × 3 clusters × 2
  loss levels × 50 seeds: 1200 runs). Loss 200 and 300‰, no jitter, seeds 1–50.
- The scripts' headers set five nodes, timeouts 20–40, heartbeat 8, and latency
  2. Each cluster line replaces all four (ADR-0015, ADR-0017); the scripts keep
  their PreVote and CheckQuorum settings and their end.
- Measures: `leader_terms` and `first_leader_tick` (run table), and
  `unavailable_ticks` and `stale_ticks` (timeline table). The report writes
  group means to the summary and the timeline summary, a bar chart of
  `leader_terms` and of `first_leader_tick` per cluster, and a line chart of
  `available` per cluster and loss level.
- Commands:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0021-short.plan docs/06-experiments/data
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0021-long.plan docs/06-experiments/data
  ```

- H2's halving and H0's row comparison are done by hand from the committed
  tables.
- Stop rule: one run of each plan at a clean revision.

## Reproducibility record

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |

[EXP-0019](EXP-0019-timing-and-size.md) · [EXP-0016](EXP-0016-checkquorum-loss.md) ·
[ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md) ·
[Methodology](methodology.md)

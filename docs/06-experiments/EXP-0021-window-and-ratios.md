---
title: "EXP-0021 — The window's length against the ratios"
type: experiment
status: verified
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

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- **The run:** a clean worktree at `1f42719` (the pre-registration commit), JAR
  SHA-256 `c4919237…b6fcb70c`. The short plan's 800 runs took about 2 seconds,
  the long plan's 1200 runs about 2.5 seconds.
- Datasets, each starting with its provenance line:
  - [exp-0021-short-runs.csv](data/exp-0021-short-runs.csv) (800 rows, SHA-256 `85fa1399…2b49aed2`);
  - [exp-0021-short-summary.csv](data/exp-0021-short-summary.csv) (16 groups, `ead0d7ec…6e955360`);
  - [exp-0021-short-timeline.csv](data/exp-0021-short-timeline.csv) (800 rows, `791624d8…6bed26d1`);
  - [exp-0021-short-timeline-summary.csv](data/exp-0021-short-timeline-summary.csv) (16 groups, `cc803404…3a3436b6`);
  - [exp-0021-short-series.csv](data/exp-0021-short-series.csv) (656 samples, `e0f16ada…fb7877f7`);
  - [exp-0021-long-runs.csv](data/exp-0021-long-runs.csv) (1200 rows, `f8dccdaa…b55bad85`);
  - [exp-0021-long-summary.csv](data/exp-0021-long-summary.csv) (24 groups, `d742f95f…eecff745`);
  - [exp-0021-long-timeline.csv](data/exp-0021-long-timeline.csv) (1200 rows, `4869d173…69cf09c5`);
  - [exp-0021-long-timeline-summary.csv](data/exp-0021-long-timeline-summary.csv) (24 groups, `a185477b…4c396736`);
  - [exp-0021-long-series.csv](data/exp-0021-long-series.csv) (1944 samples, `5a15276b…a0d5e0a7`).
- Every number below is a mean from the summary files, or a count from the run
  and timeline tables. The row comparisons of H0 and the counts were made by a
  scratch script outside the repository, reading the committed tables; every
  mean can be read from the summary files directly. The report drew 10 bar
  charts and 10 line charts; they are not committed (ADR-0011).

## Observations

Means over 50 seeds. Columns are the clusters; D, S, and W ran 800 ticks, C and
L 400. In D's and S's columns the time measures are in ticks, not halved.

**`leader_terms`:**

| Loss | Arm | C | L | D | S | W |
|---|---|---|---|---|---|---|
| 200‰ | Plain | 2.68 | 2.84 | 2.28 | 2.30 | 1.02 |
| 200‰ | PreVote | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 |
| 200‰ | CheckQuorum | 2.74 | 2.84 | 2.30 | 2.30 | 1.02 |
| 200‰ | PreVote + CheckQuorum | 1.06 | 1.02 | 1.08 | 1.02 | 1.00 |
| 300‰ | Plain | 3.80 | 3.80 | 3.64 | 4.00 | 1.28 |
| 300‰ | PreVote | 1.00 | 1.00 | **1.02** | 1.00 | 1.00 |
| 300‰ | CheckQuorum | 4.12 | 3.90 | 3.68 | 4.00 | 1.28 |
| 300‰ | PreVote + CheckQuorum | 1.46 | 1.56 | 1.42 | 1.48 | 1.00 |

**`first_leader_tick`** (CheckQuorum arms equal their twins: no check runs
before the first leader):

| Loss | Arm | C | L | D | S | W |
|---|---|---|---|---|---|---|
| 200‰ | Plain | 38.32 | 46.06 | 76.78 | 64.68 | 64.68 |
| 200‰ | PreVote | 39.58 | 50.52 | 79.68 | 72.34 | 72.34 |
| 300‰ | Plain | 47.66 | 56.28 | 96.80 | 86.54 | 86.54 |
| 300‰ | PreVote | 48.58 | 71.28 | 113.68 | 97.42 | 97.42 |

**`unavailable_ticks`:**

| Loss | Arm | C | L | D | S | W |
|---|---|---|---|---|---|---|
| 200‰ | Plain | 16.36 | 29.20 | 19.86 | 14.12 | 0.08 |
| 200‰ | CheckQuorum | 19.28 | 30.06 | 22.80 | 14.58 | 0.08 |
| 200‰ | PreVote + CheckQuorum | 2.24 | 0.60 | 4.26 | 1.78 | 0.00 |
| 300‰ | Plain | 61.52 | 77.70 | 97.10 | 88.52 | 10.72 |
| 300‰ | CheckQuorum | 64.24 | 80.12 | 112.18 | 93.52 | 10.72 |
| 300‰ | PreVote + CheckQuorum | 22.52 | 32.00 | 55.70 | 31.54 | 0.00 |

PreVote alone is 0.00 everywhere except D at 300‰ (0.16).

**`stale_ticks`** without options: 4.44, 9.56, 7.04, 3.86, and 0.04 at 200‰,
and 9.92, 16.28, 16.12, 11.78, and 1.54 at 300‰ (C, L, D, S, W). With
PreVote and CheckQuorum it is 0 everywhere.

**Runs with a second leader term, with PreVote and CheckQuorum** (and extra
terms in all 50 runs):

| Loss | C | L | D | S | W |
|---|---|---|---|---|---|
| 200‰ | 3 (+3) | 1 (+1) | 4 (+4) | 1 (+1) | 0 |
| 300‰ | 20 (+23) | 23 (+28) | 19 (+21) | 20 (+24) | 0 |

- **PreVote alone lost a leader once:** D, seed 8, 300‰ (two leader terms,
  final term 3, 8 unavailable ticks, 4 stale ticks). No other PreVote run of
  the 500 had a second leader term.
- **Terms without a leader** (`final_term` minus `leader_terms`) without
  options: 0.90 on C and 1.24 on L at 200‰, 3.02 and 3.40 at 300‰; 0.48 on S
  and 0.68 on D at 200‰, 2.38 and 2.54 at 300‰.
- **Charts:** in W's bar charts and line charts most lines lie on their twins'.
  The bar charts of `first_leader_tick` for S and W are identical, as H0(b)
  predicts. D's line chart of `available` with PreVote at 300‰ dips once near
  t=620: seed 8.

## Analysis and limitations

- **H0 supported:** (a) C's 240 run rows and 240 timeline rows for seeds 1–30,
  without the `latency` column, equal EXP-0019's rows of its control cluster;
  (b) W's and S's `first_leader_tick` are equal in all 400 pairs.
- **H1 supported:** no violation in 2000 runs.
- **H2 supported, 12 of 12:**

  | Loss | Arm | Measure | C | D (halved for ticks) | Difference | Tolerance |
  |---|---|---|---|---|---|---|
  | 200‰ | Plain | `leader_terms` | 2.68 | 2.28 | −0.40 | 0.61 |
  | 200‰ | Plain | `unavailable_ticks` | 16.36 | 9.93 | −6.43 | 10.61 |
  | 200‰ | Plain | `first_leader_tick` | 38.32 | 38.39 | +0.07 | 9.37 |
  | 200‰ | PreVote | `first_leader_tick` | 39.58 | 39.84 | +0.26 | 8.31 |
  | 200‰ | PreVote + CheckQuorum | `leader_terms` | 1.06 | 1.08 | +0.02 | 0.15 |
  | 200‰ | PreVote + CheckQuorum | `unavailable_ticks` | 2.24 | 2.13 | −0.11 | 7.56 |
  | 300‰ | Plain | `leader_terms` | 3.80 | 3.64 | −0.16 | 0.86 |
  | 300‰ | Plain | `unavailable_ticks` | 61.52 | 48.55 | −12.97 | 23.40 |
  | 300‰ | Plain | `first_leader_tick` | 47.66 | 48.40 | +0.74 | 17.90 |
  | 300‰ | PreVote | `first_leader_tick` | 48.58 | 56.84 | +8.26 | 18.46 |
  | 300‰ | PreVote + CheckQuorum | `leader_terms` | 1.46 | 1.42 | −0.04 | 0.30 |
  | 300‰ | PreVote + CheckQuorum | `unavailable_ticks` | 22.52 | 27.85 | +5.33 | 21.14 |

  - The largest differences used 61% and 55% of their tolerance (the plain
    arm's unavailable ticks at 200‰ and 300‰). In the plain arm, D was below C in all
    of leader terms, unavailable ticks, and terms without a leader, at both
    levels. That may be the finer timeout grid (41 values against 21) or
    chance; 50 seeds cannot tell.
- **H3 supported, 16 of 16:** latency 4 delayed the first leader by 7.34 to
  22.70 ticks against latency 2: L against C by 7.74 and 8.62 without PreVote
  and 10.94 and 22.70 with it (200‰, 300‰); D against S by 12.10, 10.26, 7.34,
  and 16.26.
  - Every shift exceeds the 2 × 2 = 4 ticks (8 with PreVote) of the extra hops
    alone, except D against S with PreVote at 200‰ (7.34). The rest comes from
    split votes and lost rounds: without options, terms without a leader rose
    with latency in both pairs at both levels.
- **H4 supported:** at the same 40-tick window, heartbeat 8 instead of 16 cut
  the plain arm's leader terms from 2.30 to 1.02 (200‰) and from 4.00 to 1.28
  (300‰), and its unavailable ticks from 14.12 to 0.08 and from 88.52 to 10.72.
  With PreVote and CheckQuorum, W had one leader term in all 100 runs.
- **H5 supported:** with PreVote and CheckQuorum, latency changed the mean
  leader terms by −0.04 and +0.10 (L against C) and by +0.06 and −0.06 (D
  against S), all within 0.15 and 0.30.
- **Exploratory answers:**
  - **S against C:** S is C with half the relative latency. Halved, its
    unavailable ticks are 7.06 and 44.26 against C's 16.36 and 61.52, and its
    first leader 32.34 and 43.27 against 38.32 and 47.66. Its leader terms are
    about C's (2.30 and 4.00 against 2.68 and 3.80). So less latency shortens
    elections and does not change how often a leader is deposed.
  - **W against EXP-0019's heartbeat 4** (also 5 heartbeats per minimum
    timeout): leader terms 1.02 and 1.28 against 1.03 and 1.17; halved
    unavailable ticks 0.04 and 5.36 against 0.13 and 2.37. At 300‰, 14 of W's
    50 runs had unavailable ticks, 7 of them 46–190 ticks; 4 of EXP-0019's 30
    had some, one of them 59 ticks. The same order of magnitude; so few long
    outages cannot separate the two.
  - **Unavailable ticks under latency:** without options, L had as many leader
    terms as C (2.84 against 2.68; 3.80 against 3.80) but more unavailable
    ticks (29.20 against 16.36; 77.70 against 61.52), and more stale ticks
    (9.56 against 4.44; 16.28 against 9.92). A deposal is as likely, but each
    election, and each deposed leader's discovery, takes longer.
  - **PreVote alone on D:** one leader lost in 50 runs at 300‰, where C, L,
    and S lost none in 150 (C's seeds 1–30 are EXP-0019's control runs). By
    H2's reasoning D and C share their rate, so this is one sample of a small
    rate, not a property of the doubled window. EXP-0019 saw the same event, more often, at heartbeat 12.
- **What this means:** in this model a result under loss depends on the ratios
  of heartbeat and latency to the election timeout, and on how many timeouts a
  run spans, not on the tick unit. EXP-0019's dependence on the heartbeat is a
  dependence on heartbeats per minimum timeout: W, with a doubled window at the
  same heartbeat, behaves like EXP-0019's heartbeat 4. Latency adds a fixed
  cost to every election, and does not change CheckQuorum's count.
- **Limits:**
  - five nodes only, timeouts with max = 2 × min, and no jitter;
  - loss independent per message; `available` sees partitions, not loss
    (ADR-0014);
  - H2 bounds differences of means, with tolerances from EXP-0019's spread. It
    shows that D and C are close, not that they are equal; the plain arm's
    consistent direction is unexplained;
  - 50 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `1f42719` | 2000 runs, no violations: H0–H5 supported (H2 12 of 12, H3 16 of 16). Doubling every length changed no mean beyond its tolerance; latency delayed the first leader and lengthened unavailability without changing CheckQuorum's step-downs; a doubled window at heartbeat 8 behaved like heartbeat 4 |

[EXP-0019](EXP-0019-timing-and-size.md) · [EXP-0016](EXP-0016-checkquorum-loss.md) ·
[ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md) ·
[Methodology](methodology.md)

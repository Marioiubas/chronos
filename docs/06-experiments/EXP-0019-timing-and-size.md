---
title: "EXP-0019 — Heartbeat and cluster size under message loss"
type: experiment
status: verified
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0019 — Heartbeat and cluster size under message loss

## Question and hypothesis

EXP-0014, EXP-0016, and EXP-0018 measured PreVote and CheckQuorum under loss on
one cluster: five nodes, election timeouts 20–40, heartbeat 8. How far do their
results depend on the heartbeat and on the cluster size? Plans can now vary both
([ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md)).

**Scenarios:** the four elections-only scripts of EXP-0016 and EXP-0018. They
have no faults and no commands, only message loss, and run to t=400. Each runs
on five clusters:
- five nodes with heartbeat 4, 8, and 12 (timeouts 20–40);
- three and seven nodes with heartbeat 8.

**Mechanisms, estimated before registration.** Assume independent loss `p` on
every message.
- **A follower's timeout.** A follower starts an election only after missing
  every heartbeat during its timeout of 20–40 ticks. That is about 5–10
  heartbeats at heartbeat 4, 2–5 at 8, and 1–3 at 12. The chance of missing
  them all falls geometrically with their number.
- **CheckQuorum's check** (EXP-0016's estimate). A peer stays silent through a
  20-tick window with probability about `q = (1 − (1 − p)²)^k`, where `k` is the
  number of round trips per window. `k` is about 4–5 at heartbeat 4, 2–2.5 at
  8, and 1–1.7 at 12.
  - On five nodes the check fails when 3 or 4 of the 4 peers are silent: at
    300‰ about 0.1% of windows at heartbeat 4, 2–5% at 8, and 10–25% at 12.
  - At heartbeat 8 and 300‰ (`q` ≈ 0.19, the value that matches EXP-0016's
    1.40 leader terms), it fails when both peers of a 3-node leader are silent
    (about 3.5%), and when 4 or more of the 6 peers of a 7-node leader are
    (about 1.3%).
- **More followers, more timeouts.** Each follower times out on its own, so a
  7-node cluster has three times as many chances as a 3-node one (six
  followers against two) to start an election that deposes a working leader.

Hypotheses, committed before any run:

- **H0 (control):** the cluster of five nodes with heartbeat 8 is EXP-0016's
  and EXP-0018's cluster. With the four cluster columns removed, its 360 rows
  equal EXP-0016's run rows at 100, 200, and 300‰. Its 360 timeline rows equal
  EXP-0018's.
- **H1 (safety):** `violations` is 0 in all 1800 runs.
- **H2 (the heartbeat, no options):** on five nodes at 200‰ and at 300‰, the
  plain arm's mean `unavailable_ticks` rises strictly from heartbeat 4 to 8 to
  12.
- **H3 (the heartbeat, CheckQuorum's cost with PreVote):** on five nodes at
  300‰, the mean `leader_terms` with PreVote and CheckQuorum rises strictly
  from heartbeat 4 to 8 to 12. At heartbeat 4 it is at most 1.10 (at most 3
  extra leader terms in 30 runs).
- **H4 (PreVote at a short heartbeat):** with PreVote alone on five nodes at
  heartbeat 4, `leader_terms` is 1 in all 90 runs. EXP-0014 found that at
  heartbeat 8, and a shorter heartbeat only makes a pre-vote round rarer.
- **H5 (cluster size, no options):** at heartbeat 8, at 200‰ and at 300‰, the
  plain arm's mean `leader_terms` and mean `unavailable_ticks` are both higher
  on 7 nodes than on 3.
- **H6 (cluster size, CheckQuorum's cost with PreVote):** at heartbeat 8 and
  300‰, the mean `leader_terms` with PreVote and CheckQuorum is higher on 3
  nodes than on 7.

**Exploratory, with no prediction:**
- Does PreVote alone still keep one leader per run at heartbeat 12, and on 3
  and 7 nodes?
- CheckQuorum's cost in unavailable ticks, and `stale_ticks`, on every cluster.
- Where five nodes fall between three and seven (H5, H6).

**Known before registration:**
- EXP-0016's and EXP-0018's datasets (this experiment's control cluster);
- the unit tests, which ran the demos on 3 and 7 nodes without loss;
- the cluster fixture of `verify`: 24 runs of `raft-prevote`,
  `stale-leader-checkquorum`, and the lab-session script, on five nodes with
  heartbeat 12 and on seven nodes with timeouts 30–60, at 0 and 50‰. It has no
  elections-only run and no loss above 50‰.

Counterexamples:
- H0: any differing control row.
- H1: any violation.
- H2: a mean at a longer heartbeat equal to or below the mean at a shorter
  one, at either level.
- H3: the same, or a mean above 1.10 at heartbeat 4.
- H4: any PreVote run at heartbeat 4 with two or more leader terms.
- H5: a mean on 7 nodes equal to or below the mean on 3, for either measure at
  either level.
- H6: a mean on 3 nodes equal to or below the mean on 7.

## Method and controls

- Plan: [exp-0019.plan](data/exp-0019.plan). The four elections-only scripts,
  the five clusters, loss 100, 200, and 300‰ with no jitter, seeds 1–30: 1800
  runs. Latency stays 2 ticks, the scripts' own.
- Measures: `leader_terms` (run table), and `unavailable_ticks` and
  `stale_ticks` (timeline table). The report writes:
  - group means to the summary and the timeline summary;
  - one bar chart of `leader_terms` per cluster;
  - one line chart of `available` per cluster and loss level.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0019.plan docs/06-experiments/data
  ```

- Stop rule: one run of the plan at a clean revision.

## Reproducibility record

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- **The run:** a clean worktree at `d6b2c20` (the pre-registration commit), JAR
  SHA-256 `a61324ab…7306f4`. The 1800 runs took about 4 seconds.
- Datasets, each starting with its provenance line:
  - [exp-0019-runs.csv](data/exp-0019-runs.csv) (1800 rows, SHA-256 `326f5ec2…f4550135`);
  - [exp-0019-summary.csv](data/exp-0019-summary.csv) (60 groups, `c2035fc0…d29a7e8a`);
  - [exp-0019-timeline.csv](data/exp-0019-timeline.csv) (1800 rows, `718f635a…d65ff818`);
  - [exp-0019-timeline-summary.csv](data/exp-0019-timeline-summary.csv) (60 groups, `7d135a0f…ce772633`);
  - [exp-0019-series.csv](data/exp-0019-series.csv) (2460 samples, `b00d46d4…e45eedbf`).
- Every number below is a mean from the two summary files, or a count from the
  run table. Charts are drawn by `report` (5 bar charts, 15 line charts) and are
  not committed (ADR-0011).

## Observations

**Mean `leader_terms`** over 30 seeds (1.00 means one leader for the whole run).
Columns are the clusters: five nodes with heartbeat 4, 8, and 12, then three
and seven nodes with heartbeat 8.

| Loss | Arm | n5 h4 | n5 h8 | n5 h12 | n3 h8 | n7 h8 |
|---|---|---|---|---|---|---|
| 200‰ | Plain | 1.03 | 2.50 | 5.30 | 1.80 | 3.27 |
| 200‰ | PreVote | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 |
| 200‰ | CheckQuorum | 1.03 | 2.57 | 5.50 | 1.87 | 3.30 |
| 200‰ | PreVote + CheckQuorum | 1.00 | 1.07 | 1.87 | 1.23 | 1.03 |
| 300‰ | Plain | 1.17 | 3.93 | 5.87 | 2.73 | 4.53 |
| 300‰ | PreVote | 1.00 | 1.00 | **1.13** | 1.00 | 1.00 |
| 300‰ | CheckQuorum | 1.17 | 4.23 | 5.77 | 3.07 | 4.77 |
| 300‰ | PreVote + CheckQuorum | **1.00** | 1.40 | **3.07** | **1.50** | **1.33** |

**Mean `unavailable_ticks`** (ticks without a leader able to commit, after the
first one):

| Loss | Arm | n5 h4 | n5 h8 | n5 h12 | n3 h8 | n7 h8 |
|---|---|---|---|---|---|---|
| 100‰ | Plain | 0.00 | 2.13 | 14.60 | 1.07 | 1.87 |
| 100‰ | PreVote + CheckQuorum | 0.00 | 0.00 | 2.90 | 0.00 | 0.00 |
| 200‰ | Plain | **0.13** | **16.80** | **47.67** | **3.87** | **23.93** |
| 200‰ | PreVote | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 200‰ | CheckQuorum | 0.13 | 19.23 | 60.93 | 6.37 | 25.90 |
| 200‰ | PreVote + CheckQuorum | 0.00 | 2.87 | 37.90 | 12.97 | 1.93 |
| 300‰ | Plain | **2.37** | **57.80** | **108.10** | **20.27** | **82.73** |
| 300‰ | PreVote | 0.00 | 0.00 | 1.40 | 0.00 | 0.00 |
| 300‰ | CheckQuorum | 2.37 | 59.50 | 113.30 | 35.43 | 86.27 |
| 300‰ | PreVote + CheckQuorum | 0.00 | 22.83 | 96.47 | 26.13 | 19.30 |

At 100‰, PreVote alone has 0.00 everywhere, and CheckQuorum alone equals the
plain arm except at heartbeat 12 (15.40).

**Runs with a second leader term, with PreVote and CheckQuorum** (and extra
leader terms in all 30 runs):

| Loss | n5 h4 | n5 h8 | n5 h12 | n3 h8 | n7 h8 |
|---|---|---|---|---|---|
| 100‰ | 0 | 0 | 3 (+3) | 0 | 0 |
| 200‰ | 0 | 2 (+2) | 18 (+26) | 7 (+7) | 1 (+1) |
| 300‰ | 0 | 12 (+12) | 29 (+62) | 14 (+15) | 10 (+10) |

- **PreVote alone** had a second leader term in 4 of 30 runs at heartbeat 12
  and 300‰, and in no other run (420 runs).
- **`stale_ticks`:**
  - in the arms without PreVote, it grows with the heartbeat: at 300‰, 0.60,
    10.80, and 21.03 for the plain arm at heartbeat 4, 8, and 12;
  - with PreVote, it is 0 everywhere except at heartbeat 12 and 300‰ (0.40
    alone, 0.30 with CheckQuorum).
- **`first_leader_tick`** does not depend on the heartbeat: before the first
  leader no heartbeat is sent. On five nodes it is 49.23 without PreVote and
  52.70 with it at 300‰, for every heartbeat.
- **Charts:** each bar chart has its own vertical scale (0–5 at heartbeat 4,
  0–10 elsewhere). In the line charts, a CheckQuorum arm whose data equal its
  twin's hides under it: at heartbeat 4 only two of the four lines are visible.

## Analysis and limitations

- **H0 supported:** the 360 control rows equal EXP-0016's, and the 360 control
  timeline rows equal EXP-0018's.
- **H1 supported:** no violation in 1800 runs.
- **H2 supported:** on five nodes, the plain arm's unavailable ticks rise from
  0.13 to 16.80 to 47.67 at 200‰, and from 2.37 to 57.80 to 108.10 at 300‰.
- **H3 supported:** with PreVote and CheckQuorum at 300‰, leader terms rise from
  1.00 to 1.40 to 3.07. At heartbeat 4, not one leader stepped down in 90 runs.
  - The estimate held, at its low end: 2 to 4.5 step-downs per run were
    expected at heartbeat 12 (10–25% of about 18 windows), and 62 extra terms
    were observed in 30 runs, about 2 per run.
- **H4 supported:** PreVote alone at heartbeat 4 has one leader term in all 90
  runs.
- **H5 supported:** at heartbeat 8 the plain arm has more leader terms and more
  unavailable ticks on 7 nodes than on 3 (200‰: 3.27 against 1.80 and 23.93
  against 3.87; 300‰: 4.53 against 2.73 and 82.73 against 20.27).
- **H6 supported, narrowly:** at 300‰, 1.50 leader terms on 3 nodes against
  1.33 on 7, that is 15 extra terms against 10.
  - The estimate expected a wider gap (about 19 against 7). Both counts lie
    within about one standard deviation of their estimates, if they are
    Poisson-distributed, so 30 seeds cannot tell whether the estimate is off.
- **Exploratory answers:**
  - **PreVote's "no leader lost" depends on the heartbeat.** At heartbeat 12,
    4 of 30 runs at 300‰ lost a working leader with PreVote alone. With 1–2
    heartbeats per 20 ticks, the voters a pre-candidate asks have often missed
    them too, so they grant.
  - **A short heartbeat does most of PreVote's work.** At heartbeat 4 the plain
    arm has 1.17 leader terms and 2.37 unavailable ticks at 300‰, against 3.93
    and 57.80 at heartbeat 8.
  - **CheckQuorum's cost depends on the heartbeat most of all.** With PreVote at
    300‰ it costs 0.00, 22.83, and 96.47 unavailable ticks at heartbeat 4, 8,
    and 12. At heartbeat 12 that is close to the plain arm's 108.10, so
    CheckQuorum takes back most of what PreVote gave. At heartbeat 12 it costs
    something already at 100‰.
  - **Small clusters pay more for CheckQuorum.** With PreVote at 200‰:
    12.97 unavailable ticks on 3 nodes, 2.87 on 5, and 1.93 on 7. A leader of
    3 nodes steps down when both of its peers are silent for a window; a
    leader of 7 only when 4 of its 6 are.
  - **Five nodes lie between three and seven** in every H5 and H6 comparison.
- **What this means for the earlier experiments:** EXP-0014's "PreVote stops all
  churn" and EXP-0016's "CheckQuorum is free up to 100‰" hold for heartbeat 8
  out of a 20-tick minimum timeout. Both depend on how many heartbeats fit in
  that window. Neither is a property of the rule alone.
- **Limits:**
  - one timeout range (20–40) and one latency (2 ticks); the heartbeat changes
    the ratio, not the absolute window;
  - loss is independent per message, with no jitter;
  - `available` sees partitions, not loss (ADR-0014);
  - 30 seeds per group are evidence, not proof, and H6's margin is small.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `d6b2c20` | 1800 runs: H0–H6 supported (H6 narrowly). PreVote alone lost a leader in 4/30 runs at heartbeat 12 and 300 per mille; with PreVote, CheckQuorum cost 0.00, 22.83, and 96.47 unavailable ticks at heartbeat 4, 8, and 12 |

[EXP-0014](EXP-0014-prevote-loss.md) · [EXP-0016](EXP-0016-checkquorum-loss.md) ·
[EXP-0018](EXP-0018-availability-under-loss.md) ·
[ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md) ·
[Methodology](methodology.md)

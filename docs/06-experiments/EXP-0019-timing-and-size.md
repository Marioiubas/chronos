---
title: "EXP-0019 — Heartbeat and cluster size under message loss"
type: experiment
status: planned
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

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |

[EXP-0014](EXP-0014-prevote-loss.md) · [EXP-0016](EXP-0016-checkquorum-loss.md) ·
[EXP-0018](EXP-0018-availability-under-loss.md) ·
[ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md) ·
[Methodology](methodology.md)

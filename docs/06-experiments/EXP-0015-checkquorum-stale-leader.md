---
title: "EXP-0015 — CheckQuorum and a cut-off leader"
type: experiment
status: planned
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0015 — CheckQuorum and a cut-off leader

## Question and hypothesis

With CheckQuorum ([ADR-0013](../05-decisions/0013-checkquorum.md)), does a
leader cut off from the cluster stop silently losing commands? How many does it
still lose, and what does stepping down cost with and without PreVote? Does
CheckQuorum change anything while the leader keeps its majority?

**Scenarios:**
- `stale-leader`: the leader is cut off alone. Its client sends `x=1` … `x=8`
  10, 20, …, 80 ticks after the cut. The other side gets `y=1` at +70, and the
  network heals at +90.
- `partition-majority-leader`: EXP-0002's schedule, in which the leader keeps
  three of five.

**Derived bound.** The cut-off leader receives no reply after the cut. Its
check windows are 20 ticks long, so it steps down at most 40 ticks after the
last reply, at most 40 ticks after the cut. A command at a tick where a check
also falls is handled after the check. `x=4` (+40) and every later command
therefore reach a follower.

Hypotheses, committed before any run:

- **H0 (control):** the rows of `partition-majority-leader` equal the EXP-0002
  dataset's rows exactly.
- **H1 (safety):** `violations` is 0 in all 240 runs.
- **H2 (without CheckQuorum, every command is lost):** `accepted_not_applied`
  is 8 in every one of the 80 runs of `stale-leader` and
  `stale-leader-prevote`, and `rejected` is at most 1 (only `y=1`, if the other
  side has no leader at +70).
- **H3 (with CheckQuorum, the loss is bounded):** in the 80 runs of
  `stale-leader-checkquorum` and `stale-leader-prevote-checkquorum`,
  `accepted_not_applied` is at most 3, and `rejected` is at least 5. Without
  loss, `accepted_not_applied` is also at least 1: the window that holds the
  cut still has replies, so `x=1` (+10) is always accepted.
- **H4 (CheckQuorum alone causes a disruptive rejoin):** in each condition, the
  mean `leader_terms` and the mean `final_term` of `stale-leader-checkquorum`
  are higher than those of `stale-leader`. Mechanism: after stepping down, the
  cut-off node stands for higher terms on its own, and that term deposes the
  other side's leader at the heal.
- **H5 (PreVote prevents it):** in each of the 40 paired runs,
  `stale-leader-prevote-checkquorum` has the same `leader_terms` and
  `final_term` as `stale-leader-prevote`. With PreVote, the stepped-down node
  keeps its term, and the other side runs exactly the same elections.
- **H6 (nothing changes while the leader keeps a majority):** every
  `partition-majority-leader-checkquorum` row equals its
  `partition-majority-leader` twin in every column except `events`. The
  quorum timer adds scheduler events, but no check fails.

**Known before registration:**
- **The golden master** `stale-leader prevote=on checkquorum=on` (seed 0, no
  loss): step-down at t=111, 31 ticks after the cut; `x=1` … `x=3` lost and
  `x=4` … `x=8` rejected.
- **`StaleLeaderScenarioTest`** ran seeds 1–10 without loss in all four
  `stale-leader` arms, so 40 of these 240 runs were partly known:
  - without CheckQuorum, 8 commands were lost in every run;
  - with it, between 1 and 4 were lost (the test's bound is looser than H3's),
    and the rest were rejected.
- **`RaftClusterTest`**, on a different schedule (cut at t=100, heal at t=200,
  seeds 1–10):
  - the cut-off leader stepped down within 40 ticks;
  - without PreVote its term rose before the heal in every seed (this motivated
    H4);
  - with a majority kept, CheckQuorum changed no leader or term (this motivated
    H6).

Counterexamples:
- H0: any differing control row.
- H1: any violation.
- H2: a run without CheckQuorum with fewer than 8 lost commands.
- H3: a CheckQuorum run with more than 3 lost commands or fewer than 5
  rejections, or a run without loss with none lost.
- H4: a condition where CheckQuorum alone does not raise both means.
- H5: any paired difference.
- H6: any difference outside `events`.

## Method and controls

- Plan: [exp-0015.plan](data/exp-0015.plan). It has six scenarios:
  `stale-leader` in four arms (plain, `-prevote`, `-checkquorum`,
  `-prevote-checkquorum`), and `partition-majority-leader` with and without
  `-checkquorum`.
- Seeds 1–20 and two conditions (jitter 0, loss 0; jitter 2, loss 50‰):
  240 runs. The arms share seeds, so rows pair across arms.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0015.plan docs/06-experiments/data
  ```

- Stop rule: one run of the plan at a clean revision; no seeds are added or
  removed afterwards.

## Reproducibility record

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed. Known limits in advance:
- one schedule, one cluster size, and one timing configuration;
- symmetric partitions only;
- the client never retries, so "rejected" means the client was told, not that
  the command was eventually applied;
- 20 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |

[EXP-0013](EXP-0013-prevote-partition.md) · [EXP-0016](EXP-0016-checkquorum-loss.md) ·
[ADR-0013](../05-decisions/0013-checkquorum.md) · [Methodology](methodology.md)

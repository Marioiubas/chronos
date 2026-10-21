---
title: "EXP-0015 — CheckQuorum and a cut-off leader"
type: experiment
status: verified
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

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- **The run:** clean revision `1b2c29b`, the pre-registration commit, in a
  separate worktree (source digest `f5ad3780…584f`). Its JAR has SHA-256
  `90156d90…fd03`, built by `verify` (209 tests) at that revision.
- Datasets, each starting with its provenance line:
  - [exp-0015-runs.csv](data/exp-0015-runs.csv) (240 rows, SHA-256 `eda0873f…cc9d17da`);
  - [exp-0015-summary.csv](data/exp-0015-summary.csv) (12 groups, `be8b52cc…ce0dacb8`).
- **Charts** are not committed; `report` draws them (ADR-0011). Draw them at
  `f026b65` or later, which widens charts beyond ten bars (see EXP-0016). At
  `f026b65` the same plan produced byte-identical tables below the provenance
  line.
- One run had a delayed schedule: seed 14 at 50‰ with PreVote, in both arms
  that have it. It had no leader until t=101 (EXP-0013's deviation), so its cut
  is at t=101.

## Observations

Means over 20 seeds, with minimum–maximum. "Lost" is `accepted_not_applied`,
the old leader's commands accepted and never applied. "`y=1`" is the number of
runs in which the other side's command was applied.

| Scenario | Conditions | `leader_terms` | `final_term` | Lost | `rejected` | `y=1` |
|---|---|---|---|---|---|---|
| stale-leader | jitter 0, loss 0 | 2.00 (2–2) | 2.05 (2–3) | 8.00 (8–8) | 0.00 | 20/20 |
| stale-leader-prevote | jitter 0, loss 0 | 2.00 (2–2) | 2.20 (2–3) | 8.00 (8–8) | 0.00 | 20/20 |
| stale-leader-checkquorum | jitter 0, loss 0 | **2.70 (2–3)** | **3.90 (2–5)** | **2.05 (2–3)** | 5.95 | 20/20 |
| stale-leader-prevote-checkquorum | jitter 0, loss 0 | 2.00 (2–2) | 2.20 (2–3) | **2.55 (2–3)** | 5.45 | 20/20 |
| stale-leader | jitter 2, loss 50‰ | 2.05 (2–3) | 2.40 (2–4) | 8.00 (8–8) | 0.00 | 20/20 |
| stale-leader-prevote | jitter 2, loss 50‰ | 2.00 (2–2) | 2.45 (2–4) | 8.00 (8–8) | 0.05 | 19/20 |
| stale-leader-checkquorum | jitter 2, loss 50‰ | **2.60 (2–3)** | **4.00 (2–6)** | **2.40 (2–3)** | 5.60 | 20/20 |
| stale-leader-prevote-checkquorum | jitter 2, loss 50‰ | 2.05 (2–3) | 2.50 (2–4) | **2.00 (1–3)** | 6.10 | 18/20 |
| partition-majority-leader | jitter 0, loss 0 | 2.00 (2–2) | 6.05 (5–7) | 0.00 | 1.00 | — |
| partition-majority-leader-checkquorum | jitter 0, loss 0 | 2.00 (2–2) | 6.05 (5–7) | 0.00 | 1.00 | — |
| partition-majority-leader | jitter 2, loss 50‰ | 2.00 (2–2) | 6.25 (5–8) | 0.00 | 1.00 | — |
| partition-majority-leader-checkquorum | jitter 2, loss 50‰ | 2.00 (2–2) | 6.25 (5–8) | 0.00 | 1.00 | — |

- **Commands lost with CheckQuorum**, counted in runs:

  | Arm | 1 lost | 2 lost | 3 lost |
  |---|---|---|---|
  | CheckQuorum, no loss | — | 19 | 1 |
  | CheckQuorum, 50‰ | — | 12 | 8 |
  | PreVote + CheckQuorum, no loss | — | 9 | 11 |
  | PreVote + CheckQuorum, 50‰ | 8 | 4 | 8 |

  The arms differ because PreVote elects the first leader 4 ticks later, which
  shifts where the 20-tick check windows fall relative to the cut. Under loss,
  the last reply can come before the cut, so the step-down can come earlier.
- **CheckQuorum alone:** a third leader term appeared in 14 of 20 runs without
  loss and in 12 of 20 at 50‰, against 0 and 1 without CheckQuorum. Seed 1
  without loss shows how (`stale-leader checkquorum=on seed=1`, leaders
  `term1:n4,term2:n1,term5:n2`):
  - n4 stepped down at t=106 and then stood alone for terms 2 and 3;
  - after the heal, its term 3 reached n1, the other side's term-2 leader,
    through an AppendEntries reply, and n1 stepped down;
  - n4's log was too old for it to win, and n2 won term 5 at t=203.
- **`y=1` refused:**
  - in seed 15 at 50‰, in both PreVote arms: the four-node side had no leader
    at t=150;
  - in seed 1 at 50‰, with PreVote and CheckQuorum only. See H5.
- **Majority kept:** with CheckQuorum, each majority-leader run had 10 to 13
  more scheduler events (the quorum timers) and was otherwise identical.

## Analysis and limitations

- **H0 supported:** 40 of 40 control rows equal EXP-0002's.
- **H1 supported:** no violation in 240 runs.
- **H2 supported:** without CheckQuorum, the cut-off leader accepted and lost
  all 8 commands in 80 of 80 runs. The one refusal was `y=1` (seed 15, PreVote,
  50‰).
- **H3 supported:**
  - with CheckQuorum, 1 to 3 commands were lost and 5 to 7 rejected in every
    one of the 80 runs;
  - without loss, at least 2 were always lost;
  - the bound held exactly: no run lost `x=4`.
- **H4 supported:** CheckQuorum alone raised the mean leader terms from 2.00 to
  2.70 and from 2.05 to 2.60, and the mean final term from 2.05 to 3.90 and
  from 2.40 to 4.00. CheckQuorum without PreVote turns a quiet minority side
  into a disruptive one.
- **H5 not supported, in 1 of 40 pairs.** In seed 1 at 50‰,
  `stale-leader-prevote-checkquorum` has 3 leader terms and final term 3,
  against 2 and 2 with PreVote alone. The trace
  (`stale-leader prevote=on checkquorum=on seed=1 jitter=2 loss=50`) shows the
  mechanism:
  - n5 won term 2 on the four-node side at t=118. In its first window, up to
    t=138, it heard only from n2:
    - n1's reply was lost, and so was n5's next heartbeat to n1;
    - n3's first AppendEntries and its reply at t=130 were both lost;
    - jitter delayed the third round's replies past t=138.
  - With 2 of 5, n5 stepped down although nothing had failed. The side was
    leaderless when `y=1` arrived at t=150, and n5 won term 3 at t=172.

  This is CheckQuorum's cost under loss, which EXP-0016 measures, appearing
  here on a side that can reach only three peers. H5 did not allow for it.
  The other 39 pairs are equal, as predicted: with PreVote, the stepped-down
  node keeps its term and never disrupts.
- **H6 supported:** while the leader keeps a majority, CheckQuorum changes
  nothing but scheduler events (40 of 40 rows).
- **What CheckQuorum buys:** in this schedule, the client of a cut-off leader is
  told "no leader here" for 5 to 7 of its 8 commands instead of 0. It still
  loses the commands sent in the first 20 to 30 ticks.
- **Limits:**
  - one schedule, one cluster size, and one timing configuration;
  - symmetric partitions only;
  - the client never retries, so "rejected" means the client was told, not
    that the command was eventually applied;
  - 20 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `1b2c29b` | 240 runs: H0–H4 and H6 supported; H5 not supported in 1 of 40 pairs (a spurious step-down on the majority side at 50‰). With CheckQuorum, lost commands fell from 8 to 1–3 |

[EXP-0013](EXP-0013-prevote-partition.md) · [EXP-0016](EXP-0016-checkquorum-loss.md) ·
[ADR-0013](../05-decisions/0013-checkquorum.md) · [Methodology](methodology.md)

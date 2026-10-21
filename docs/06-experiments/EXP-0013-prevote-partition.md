---
title: "EXP-0013 — PreVote and the disruptive rejoin"
type: experiment
status: verified
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0013 — PreVote and the disruptive rejoin

## Question and hypothesis

Does PreVote ([ADR-0012](../05-decisions/0012-prevote.md)) remove the disruptive
rejoin that [EXP-0002](EXP-0002-majority-partition.md) measured, without
changing safety? What does it cost on the side that must elect a new leader?
Hypotheses, committed before any run:

- **H0 (control):** the rows of the two scenarios without PreVote equal the
  EXP-0002 dataset's rows exactly. With PreVote off, nothing changed.
- **H1 (safety unchanged):** `violations` is 0 in all 160 runs, in both arms.
  `accepted_not_applied` is 1 in every minority-leader run (the cut-off leader's
  `a=1`) and 0 in every majority-leader run, in both arms.
- **H2 (no disruptive rejoin):** `leader_terms` is 1 in every one of the 40
  majority-leader runs with PreVote: the leader elected before the partition is
  never deposed. In EXP-0002 it was 2 in all 40 runs without PreVote.
- **H3 (no term inflation):** in the majority-leader runs with PreVote, the mean
  `final_term` is at most 2 in each condition. It was 6.05 and 6.25 without
  PreVote.
- **H4 (liveness cost, directional):** in the minority-leader runs, the
  three-node side is leaderless at t=150 (`rejected` = 2: `b=2` refused) in at
  least as many runs with PreVote as without. It was 4 of 40 without PreVote.

**Known before registration** (not part of this dataset):
- the default-seed golden master for majority-leader with PreVote (one leader,
  term 1 throughout);
- `RaftClusterTest`, which uses a different schedule (partition at t=100,
  heal at t=200): in 10 of 10 seeds the rejoin did not depose the leader, and in
  one minority-leader seed (10) the three-node side split its votes until after
  the heal.

The second observation motivated H4's direction.

Counterexamples: any differing control row (H0); any violation, or an
`accepted_not_applied` other than predicted (H1); any majority-leader PreVote run
with `leader_terms` ≠ 1 (H2); a group mean `final_term` above 2 (H3); fewer
leaderless minority-leader runs with PreVote than without (H4).

## Method and controls

- Plan: [exp-0013.plan](data/exp-0013.plan). The EXP-0002 schedule (partition
  at t=80, `a=1` at t=90, `b=2` and `c=3` at t=150, heal at t=170, horizon
  t=300) runs in four scenarios: both placements, each with and without
  PreVote.
- Seeds 1–20 and two conditions (jitter 0, loss 0; jitter 2, loss 50‰):
  160 runs. Each arm uses the same seeds, so its rows pair with the other arm's.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0013.plan docs/06-experiments/data
  ```

- Stop rule: one run of the plan at a clean revision; no seeds are added or
  removed afterwards.
- **Deviation (2026-10-21, before any result was read).** The first attempt, at
  `75e61f2`, aborted: one run, PreVote with jitter 2, loss 50‰, and seed 14,
  had no leader at t=80. Its candidates split terms 1 and 2, and n4 first led
  term 3 at t=101. The scenario threw instead of reporting the run, so no
  dataset was written.
  - The scenario now starts its whole schedule at the first tick with a leader,
    keeping every interval, and reports the wait as `delay=` in its summary
    line.
  - Every other run has delay 0, including every run without PreVote (the
    control) and the golden masters, so they are unchanged.
  - The plan and the hypotheses are unchanged. That run's partition starts at
    t=101.

## Reproducibility record

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- Clean revision `3053ad2` (source digest `0f02e610…a611`); JAR SHA-256
  `f90343c6…33d0`, built by `verify` (194 tests) at that revision.
- Datasets, each starting with its provenance line:
  - [exp-0013-runs.csv](data/exp-0013-runs.csv) (160 rows, SHA-256 `ff13ebeb…86c5`);
  - [exp-0013-summary.csv](data/exp-0013-summary.csv) (8 groups, `af7fa8cb…d145`).
- Two runs had a delayed schedule, both PreVote with seed 14, jitter 2, and
  loss 50‰: `delay=21` in both placements. A scan of all 80 PreVote runs'
  summary lines found no other.

## Observations

Means over 20 seeds, with minimum–maximum. "Leaderless" counts the minority-leader
runs in which `b=2` was refused because the three-node side had no leader at
its command time (`rejected` = 2).

| Placement | Conditions | PreVote | `leader_terms` | `final_term` | First leader tick | Leaderless |
|---|---|---|---|---|---|---|
| minority-leader | jitter 0, loss 0 | off | 2.00 (2–2) | 2.65 (2–5) | 27.30 (24–32) | 2 (seeds 5, 9) |
| minority-leader | jitter 0, loss 0 | on | 2.00 (2–2) | 2.55 (2–4) | 31.30 (28–36) | 2 (seeds 3, 18) |
| minority-leader | jitter 2, loss 50‰ | off | 2.10 (2–3) | 2.85 (2–8) | 33.05 (25–58) | 2 (seeds 7, 20) |
| minority-leader | jitter 2, loss 50‰ | on | 2.00 (2–2) | 2.70 (2–4) | 41.55 (30–101) | 5 (seeds 1, 3, 11, 15, 19) |
| majority-leader | jitter 0, loss 0 | off | 2.00 (2–2) | 6.05 (5–7) | 27.30 (24–32) | — |
| majority-leader | jitter 0, loss 0 | on | **1.00 (1–1)** | **1.00 (1–1)** | 31.30 (28–36) | — |
| majority-leader | jitter 2, loss 50‰ | off | 2.00 (2–2) | 6.25 (5–8) | 33.05 (25–58) | — |
| majority-leader | jitter 2, loss 50‰ | on | **1.00 (1–1)** | **1.20 (1–3)** | 41.55 (30–101) | — |

- **Control:** every row of the two scenarios without PreVote (80 rows) is
  byte-identical to the EXP-0002 dataset.
- **Safety:** `violations` is 0 in all 160 runs. `accepted_not_applied` is 1 in
  each of the 80 minority-leader runs and 0 in each of the 80 majority-leader
  runs, with and without PreVote.
- **Final terms above 1 with PreVote** (majority-leader at 50‰: 2 runs with term
  2, one with term 3) come from split votes in the *first* election, before the
  partition. Seed 14 is the term-3 case: its first leader appeared at t=101.
  Every one of these runs has exactly one leader term.

## Analysis and limitations

- **H0 supported:** with PreVote off, nothing changed (80 of 80 rows identical).
- **H1 supported:** no violation in 160 runs, and the cut-off leader's `a=1` was
  never applied, with or without PreVote.
- **H2 supported:** in all 40 majority-leader runs with PreVote, the leader
  elected before the partition was the only leader of the run. Without PreVote,
  all 40 had a second leader. The disruptive rejoin is gone in every run
  measured.
- **H3 supported:** mean final terms of 1.00 and 1.20, against 6.05 and 6.25. The
  cut-off pair never raised its term.
- **H4 supported:** the three-node side was leaderless when `b=2` arrived in 7 of
  40 PreVote runs, against 4 of 40 without. The difference is in the 50‰ group
  (5 against 2).
  - **Mechanism:** pre-votes are not exclusive and do not reset the voter's
    timer, so two pre-candidates of the side can both pass and then split the
    real vote. With three reachable members, every election needs all three
    votes.
  - The same mechanism delayed seed 14's *first* election to t=101 (the
    deviation).
- **Cost of the extra phase:** the first leader came 4.0 ticks later on average
  without loss (31.30 against 27.30) and 8.5 ticks later at 50‰. PreVote also
  sent more messages: more drops, because pre-votes cross the partition too.
- **Limits:**
  - One schedule and one cluster size.
  - Symmetric partitions only.
  - No CheckQuorum, so a cut-off leader keeps believing it leads (`c=3` to its
    follower is still rejected with a hint pointing at it).
  - The schedule moved for 2 of 160 runs (the deviation).
  - 20 seeds per group are evidence, not proof. The H4 difference (7 against 4)
    is small, and its direction was predicted from one known case.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `75e61f2` | Aborted, with no dataset: no leader at t=80 in one PreVote run (seed 14, jitter 2, loss 50‰); the scenario threw. See the deviation under Method |
| 2026-10-21 | `3053ad2` | 160 runs: H0–H4 supported. With PreVote, one leader per majority-leader run (40/40, against 0/40 without); leaderless three-node side in 7/40 against 4/40 |

[EXP-0002](EXP-0002-majority-partition.md) · [EXP-0014](EXP-0014-prevote-loss.md) ·
[ADR-0012](../05-decisions/0012-prevote.md) · [Methodology](methodology.md)

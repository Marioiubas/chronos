---
title: "EXP-0013 — PreVote and the disruptive rejoin"
type: experiment
status: planned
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

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed. Known limits in advance:
- one schedule and one cluster size;
- symmetric partitions only;
- no CheckQuorum, so a cut-off leader keeps believing it leads;
- 20 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `75e61f2` | Aborted, with no dataset: no leader at t=80 in one PreVote run (seed 14, jitter 2, loss 50‰); the scenario threw. See the deviation under Method |

[EXP-0002](EXP-0002-majority-partition.md) · [EXP-0014](EXP-0014-prevote-loss.md) ·
[ADR-0012](../05-decisions/0012-prevote.md) · [Methodology](methodology.md)

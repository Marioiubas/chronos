---
title: "EXP-0018 — Availability under message loss"
type: experiment
status: planned
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0018 — Availability under message loss

## Question and hypothesis

EXP-0011, EXP-0014, and EXP-0016 counted leader terms under loss. They could not
say how long a cluster had *no* leader able to commit. Nor could EXP-0011
answer, without a manual replay, whether a run that had not converged at the
horizon was still settling or had diverged. Timelines
([ADR-0014](../05-decisions/0014-time-series-metrics.md)) measure both.

**Scenarios:** the four elections-only scripts of EXP-0016: no faults and no
commands, only message loss, run to t=400.

Hypotheses, committed before any run:

- **H0 (control):** the run table equals EXP-0016's dataset exactly.
- **H1 (no loss, no gaps):** at 0‰, in all 120 runs:
  - `unavailable_ticks` and `stale_ticks` are 0;
  - `settled_tick` equals the run's `first_leader_tick` in the EXP-0016 dataset.
- **H2 (PreVote keeps a leader available):** at 300‰, the mean
  `unavailable_ticks` with PreVote alone is at most a tenth of the mean without
  it. EXP-0014 found no leader deposed with PreVote, while without it every
  extra leader term needs an election of at least 20 ticks.
- **H3 (CheckQuorum changes nothing up to 100‰):** at 0, 50, and 100‰, each
  CheckQuorum run's timeline row equals its twin's (`unavailable_ticks`,
  `stale_ticks`, and `settled_tick`). EXP-0016 found no step-down at those
  levels.
- **H4 (CheckQuorum's cost with PreVote):** at 300‰, the mean
  `unavailable_ticks` of PreVote with CheckQuorum is higher than that of
  PreVote alone. EXP-0016 found 12 of 30 runs with a step-down.
- **H5 (the timeline reproduces EXP-0011's manual replays):** the 12 runs
  without PreVote and CheckQuorum that had not converged are seeds 11, 17, 27,
  and 28 at 200‰, and seeds 2, 4, 6, 8, 9, 13, 15, and 22 at 300‰. EXP-0011's
  replays found an election in the last 25 ticks of each. In each of these 12,
  `settled_tick` is therefore missing (no available leader at t=400) or at
  least 375.

**Exploratory, with no prediction:** the same classification for the
non-converged runs of the other three arms. Did the horizon cut an election
short there too?

**Known before registration:**
- EXP-0016's whole dataset (this experiment's control);
- EXP-0011's replay findings (H5);
- the smoke plan's timeline fixture, which has no elections-only runs.

Counterexamples:
- H0: any differing row.
- H1: a nonzero gap at 0‰, or a `settled_tick` other than the first leader
  tick.
- H2: a ratio above a tenth.
- H3: any paired difference at 0–100‰.
- H4: a lower or equal mean at 300‰.
- H5: one of the 12 runs settled before t=375.

## Method and controls

- Plan: [exp-0018.plan](data/exp-0018.plan). The four elections-only scripts
  (plain, PreVote, CheckQuorum, both), loss 0, 50, 100, 200, and 300‰, seeds
  1–30: 600 runs. It has `series available` and `series term`, so ten line
  charts are drawn: one per series and loss level, each with four lines.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0018.plan docs/06-experiments/data
  ```

- Stop rule: one run of the plan at a clean revision.

## Reproducibility record

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed. Known limits in advance:
- `available` uses the partition's sides, not message loss. Here there is no
  partition, so it means "an up leader with the highest term among up nodes",
  even if its messages are being lost;
- one cluster size, one timing configuration, and one horizon;
- 30 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |

[EXP-0011](EXP-0011-loss-and-elections.md) · [EXP-0016](EXP-0016-checkquorum-loss.md) ·
[EXP-0017](EXP-0017-stale-leader-time.md) · [ADR-0014](../05-decisions/0014-time-series-metrics.md) ·
[Methodology](methodology.md)

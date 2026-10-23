---
title: "EXP-0018 — Availability under message loss"
type: experiment
status: verified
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

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- **The run:** the same clean revision and JAR as EXP-0017: `cdf713f`, JAR
  SHA-256 `49527d21…772c`.
- Datasets, each starting with its provenance line:
  - [exp-0018-runs.csv](data/exp-0018-runs.csv) (600 rows, SHA-256 `0f0cea7f…2cfff6fc`);
  - [exp-0018-summary.csv](data/exp-0018-summary.csv) (20 groups, `956d1f1d…331b2b68`);
  - [exp-0018-timeline.csv](data/exp-0018-timeline.csv) (600 rows, `273715e6…500aedc0`);
  - [exp-0018-series.csv](data/exp-0018-series.csv) (1640 samples, `e4746d95…52076701`).

## Observations

Mean `unavailable_ticks` over 30 seeds, with minimum–maximum. Below it: runs
whose last leader was still available at t=400 (`settled_tick` present).

| Loss | Plain | PreVote | CheckQuorum | PreVote + CheckQuorum |
|---|---|---|---|---|
| 0‰ | 0.00 | 0.00 | 0.00 | 0.00 |
| 50‰ | 0.13 (0–4) | 0.00 | 0.13 (0–4) | 0.00 |
| 100‰ | 2.13 (0–24) | 0.00 | 2.13 (0–24) | 0.00 |
| 200‰ | 16.80 (0–63) | 0.00 | 19.23 (0–63) | **2.87 (0–67)** |
| 300‰ | **57.80 (0–148)** | **0.00** | 59.50 (4–148) | **22.83 (0–114)** |
| settled at 300‰ | 24/30 | 30/30 | 24/30 | 28/30 |

- **`stale_ticks`:**
  - 0 in every run with PreVote, with or without CheckQuorum, at every level;
  - without PreVote, means of 4.43 and 10.80 at 200‰ and 300‰, and 4.37 and
    10.10 with CheckQuorum alone.

  A leader that steps down under CheckQuorum is never stale. Staleness here
  comes only from a leader that has not yet heard of a higher term.
- **Shape over time at 300‰** (`available`, mean over 30 seeds):
  - with PreVote, the curve reaches 1.00 by t=160 and stays there;
  - without it, the curve hovers between about 0.7 and 0.9 after the first
    elections;
  - PreVote with CheckQuorum lies in between, with dips where leaders gave way.
- **EXP-0011's 12 runs** (no PreVote, no CheckQuorum, not converged): no
  available leader at t=400 in 3 (seeds 2, 15, and 22 at 300‰). The other 9
  settled at t=379 to t=400.
- **Exploratory, the other arms:**
  - CheckQuorum alone left 12 runs not converged as well, partly different
    seeds (7 and 27 instead of 6 and 15 at 300‰). Each has no available
    leader at the end (3) or settled at t=379 or later (9);
  - PreVote alone has no non-converged run;
  - PreVote with CheckQuorum has one (seed 8 at 300‰), with no available
    leader at t=400.

## Analysis and limitations

- **H0 supported:** 600 of 600 rows equal EXP-0016's.
- **H1 supported:** at 0‰, no gap and no stale tick in 120 runs, and every run
  settled exactly at its first leader tick.
- **H2 supported, more strongly than predicted:** with PreVote alone, not one
  tick without an available leader after the first, in all 150 runs at every
  loss level. The prediction was "at most a tenth" of the plain arm's 57.80.
- **H3 supported:** at 0–100‰, every CheckQuorum run's timeline equals its
  twin's (180 pairs).
- **H4 supported:** at 300‰, 22.83 ticks with PreVote and CheckQuorum against
  0.00 with PreVote alone. That is the cost of the 12 step-downs found in
  EXP-0016, now in ticks.
- **H5 supported:** the timeline reproduces EXP-0011's manual replays
  automatically. All 12 non-converged runs either had an election running at
  the horizon or had a leader for at most 21 ticks.
  - The answer to EXP-0011's open question: these runs were *settling* when the
    horizon cut them off. None had a long-settled leader with diverged logs.
  - The same holds for every non-converged run of the other arms.
- **What PreVote buys, in ticks:** at 300‰, an unprotected cluster spends about
  58 of its ~350 ticks after the first election with no leader able to commit;
  with PreVote it spends none.
- **Limits:**
  - `available` uses partitions, not message loss. With no partition here, it
    means "an up leader with the highest term among up nodes", even while its
    messages are being lost (since v1.14 the `confirmed` series sees loss:
    [EXP-0029](EXP-0029-confirmed-under-loss.md));
  - one cluster size, one timing configuration, and one horizon;
  - 30 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `cdf713f` | 600 runs: H0–H5 supported. With PreVote, an available leader at every tick after the first at every loss level; at 300 per mille 57.80 unavailable ticks without it; EXP-0011's non-converged runs were settling |

[EXP-0011](EXP-0011-loss-and-elections.md) · [EXP-0016](EXP-0016-checkquorum-loss.md) ·
[EXP-0017](EXP-0017-stale-leader-time.md) · [ADR-0014](../05-decisions/0014-time-series-metrics.md) ·
[Methodology](methodology.md)

---
title: "EXP-0017 — How long a stale leader lasts"
type: experiment
status: planned
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0017 — How long a stale leader lasts

## Question and hypothesis

EXP-0015 inferred the life of a cut-off leader from its clients' command
outcomes. With timelines ([ADR-0014](../05-decisions/0014-time-series-metrics.md)),
it can be measured directly:
- How many ticks does a stale leader exist?
- How long is the cluster without an available leader?
- When does it settle?

Each is measured with and without PreVote and CheckQuorum.

**Scenario:** `stale-leader`, as in EXP-0015. The leader is cut off alone at
the cut tick C (t=80, or the first tick with a leader), and the network heals
at C+90. **Measures** (ADR-0014):
- `stale_ticks`: ticks in which some up node believes it leads but could not
  commit;
- `unavailable_ticks`: ticks without such a leader, after the first one;
- `settled_tick`: from when the final leader stays available.

**Derived bounds:**
- **Without CheckQuorum,** the cut-off leader learns of a higher term no earlier
  than the heal. A message delivered while the partition stands is dropped. It
  is therefore stale from C to at least C+89: at least 90 ticks.
- **With CheckQuorum,** it steps down at most 40 ticks after the cut (EXP-0015's
  bound). Without loss, the `x=2` command at C+20 was always accepted
  (EXP-0015), so it is still leading at the end of tick C+20: stale for 21 to
  40 ticks.

Hypotheses, committed before any run:

- **H0 (control):** the run table equals EXP-0015's rows for these four
  scenarios exactly. Timelines change no run.
- **H1 (without CheckQuorum):** `stale_ticks` is at least 90 in each of the 80
  runs of `stale-leader` and `stale-leader-prevote`.
- **H2 (with CheckQuorum, no loss):**
  - in `stale-leader-prevote-checkquorum`, `stale_ticks` is between 21 and 40
    in all 20 runs without loss;
  - in `stale-leader-checkquorum`, it is at least 21 and at most 60. The extra
    20 allow for the other side's leader, which is briefly stale after the heal
    while the cut-off node's higher term reaches it.
- **H3 (with CheckQuorum, 50‰):** in each arm, the mean `stale_ticks` with
  CheckQuorum is less than half the mean without it.
- **H4 (PreVote with CheckQuorum, no loss):** in each of the 20 paired runs
  without loss, `stale-leader-prevote-checkquorum` has the same
  `unavailable_ticks` and `settled_tick` as `stale-leader-prevote`. The other
  side runs the same elections, and the old leader is never available in
  either.
- **H5 (settling):** `settled_tick` is present in all 160 runs.
  - Without loss, it comes before the heal (below C+90) in every run of
    `stale-leader`, `stale-leader-prevote`, and
    `stale-leader-prevote-checkquorum`. The leader the other side elects during
    the cut is never deposed.
  - In every `stale-leader-checkquorum` run with a third leader term, it comes
    after the heal (above C+90). This is the disruptive rejoin.
- **H6 (cost of the disruption):** in each condition, the mean
  `unavailable_ticks` of `stale-leader-checkquorum` is higher than that of
  `stale-leader`.

**Known before registration:**
- EXP-0015's whole dataset (its run table is this experiment's control);
- the golden master's timeline (seed 0, PreVote and CheckQuorum): stale for 31
  ticks, unavailable for 24, settled at t=104;
- the smoke plan's timeline fixture, which has no `stale-leader` runs;
- a line-chart check with `raft`, `replicate`, and the two partition demos, at
  seeds 101–103, outside every plan.

Counterexamples:
- H0: any differing row.
- H1: a run without CheckQuorum with fewer than 90 stale ticks.
- H2: a run outside its range.
- H3: a mean at or above half.
- H4: any paired difference.
- H5: a missing `settled_tick`, or a run on the wrong side of the heal.
- H6: a lower or equal mean.

## Method and controls

- Plan: [exp-0017.plan](data/exp-0017.plan). Four `stale-leader` arms, seeds
  1–20, and two conditions (no loss; jitter 2, loss 50‰): 160 runs. It has
  `series available` and `series leaders` lines, so `report` also writes the
  timeline and series tables and four line charts.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0017.plan docs/06-experiments/data
  ```

- Stop rule: one run of the plan at a clean revision.

## Reproducibility record

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed. Known limits in advance:
- `available` uses the partition's sides, not message loss: a leader whose
  messages are all lost still counts (ADR-0014);
- the series table samples every 10 ticks, while the time metrics use every
  tick;
- one schedule, one cluster size, and one timing configuration.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |

[EXP-0015](EXP-0015-checkquorum-stale-leader.md) · [EXP-0018](EXP-0018-availability-under-loss.md) ·
[ADR-0014](../05-decisions/0014-time-series-metrics.md) · [Methodology](methodology.md)

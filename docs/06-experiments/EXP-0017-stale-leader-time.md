---
title: "EXP-0017 — How long a stale leader lasts"
type: experiment
status: verified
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

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- **The run:** clean revision `cdf713f`, the pre-registration commit, in a
  separate worktree (source digest `a875dd3a…0107`). Its JAR has SHA-256
  `49527d21…772c`, built by `verify` (226 tests) at that revision.
- Datasets, each starting with its provenance line:
  - [exp-0017-runs.csv](data/exp-0017-runs.csv) (160 rows, SHA-256 `086b6c3d…49321172`);
  - [exp-0017-summary.csv](data/exp-0017-summary.csv) (8 groups, `4a5985be…89d8f02c`);
  - [exp-0017-timeline.csv](data/exp-0017-timeline.csv) (160 rows, `10457cd2…d90cafbb`);
  - [exp-0017-series.csv](data/exp-0017-series.csv) (504 samples, `cdb989f7…e63d2c62`).
- Line charts are not committed; `report` draws them (ADR-0011).

## Observations

Means over 20 seeds, with minimum–maximum. C is the cut tick: t=80, or t=101
for the one delayed run.

| Scenario | Conditions | `stale_ticks` | `unavailable_ticks` | `settled_tick` − C |
|---|---|---|---|---|
| stale-leader | no loss | 93.40 (90–97) | 24.30 (19–47) | 24.30 (19–47) |
| stale-leader-prevote | no loss | 92.50 (90–96) | 33.15 (21–64) | 33.15 (21–64) |
| stale-leader-checkquorum | no loss | **30.75 (26–37)** | **44.65 (19–58)** | **91.15 (19–127)** |
| stale-leader-prevote-checkquorum | no loss | **31.30 (28–36)** | 33.15 (21–64) | 33.15 (21–64) |
| stale-leader | 50‰ | 93.40 (90–99) | 28.55 (18–69) | 34.05 (18–159) |
| stale-leader-prevote | 50‰ | 93.45 (90–97) | 37.95 (0–100) | 39.40 (27–100) |
| stale-leader-checkquorum | 50‰ | **32.85 (27–47)** | **51.35 (22–85)** | **93.40 (22–159)** |
| stale-leader-prevote-checkquorum | 50‰ | **25.50 (15–35)** | 39.65 (0–100) | 42.10 (27–100) |

- **Shape over time** (`leaders`, mean without loss):
  - without CheckQuorum, two nodes believe they lead for most of the cut, and
    the mean is 2.00 from about t=130 to t=160;
  - with CheckQuorum it never rises much above 1;
  - with CheckQuorum alone it drops to 0.30 around t=180–190. This is the
    election that follows the disruptive rejoin.
- **The two extreme PreVote runs at 50‰:**
  - **Seed 15 (100 unavailable ticks):** the four-node side split its votes
    from the cut to t=180, as in EXP-0015, where its `y=1` was refused.
  - **Seed 14 (0 unavailable ticks):** this is the delayed run. Its first
    leader appeared at t=101 and was cut off in the same tick, so no leader was
    available at the end of any tick before the other side elected one at
    t=130. "From the first available tick" therefore starts at t=130, and the
    29 leaderless ticks before it are not counted. That is an edge of the
    metric's definition, not a measurement of zero.

## Analysis and limitations

- **H0 supported:** 160 of 160 rows equal EXP-0015's. Measuring timelines
  changed no run.
- **H1 supported:** without CheckQuorum, the stale leader lasted 90 to 99 ticks
  in all 80 runs. The lower bound of 90 was met exactly.
- **H2 supported:** without loss, 28 to 36 ticks with PreVote and CheckQuorum
  (bound 21–40), and 26 to 37 with CheckQuorum alone (bound 21–60).
  - The allowance for a post-heal episode was not needed in the CheckQuorum
    arm.
  - The 26-tick minimum is below the PreVote arm's 28. Each arm's own election
    timing shifts where its check windows fall.
- **H3 supported:** at 50‰, mean 32.85 against 93.40, and 25.50 against
  93.45.
- **H4 supported:** without loss, all 20 PreVote-and-CheckQuorum runs have the
  same `unavailable_ticks` and `settled_tick` as PreVote alone.
- **H5 supported:**
  - every run settled;
  - without loss, every run of the three other arms settled before the heal;
  - all 26 CheckQuorum-alone runs with a third leader term settled after it.
- **H6 supported:** CheckQuorum alone raised the mean unavailable time from
  24.30 to 44.65 ticks, and from 28.55 to 51.35. The disruptive rejoin costs
  about 20 ticks without a leader.
- **Synthesis with EXP-0015:**
  - CheckQuorum cuts a stale leader's life from at least 90 ticks to about 30;
  - with PreVote, it does so without adding a single unavailable tick (H4);
  - without PreVote, it trades the stale leader for about 20 more leaderless
    ticks after the heal.
- **Limits:**
  - `available` uses the partition's sides, not message loss; a leader whose
    messages are all lost still counts (ADR-0014);
  - "from the first available tick" misses a leaderless stretch that comes
    before any available leader (seed 14 above);
  - the series table samples every 10 ticks; the time metrics use every tick;
  - one schedule, one cluster size, and one timing configuration.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `cdf713f` | 160 runs: H0–H6 supported. Stale leader 90–99 ticks without CheckQuorum, about 30 with it; with PreVote, no extra unavailable tick |

[EXP-0015](EXP-0015-checkquorum-stale-leader.md) · [EXP-0018](EXP-0018-availability-under-loss.md) ·
[ADR-0014](../05-decisions/0014-time-series-metrics.md) · [Methodology](methodology.md)

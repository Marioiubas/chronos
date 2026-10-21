---
title: "ADR-0014 — Time-series metrics (v1.3)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# ADR-0014 — Time-series metrics (v1.3)

## Context

The owner chose v1.3 together with v1.2 (2026-10-21): "start with checkquorum
and continue with time series metrics".

Every metric so far is an end-of-run summary
([ADR-0011](0011-experiment-runner.md): "Metrics are end-of-run summaries, with
no time series"). Four experiments ran into that limit:
- **EXP-0011:** `converged` is a snapshot at the horizon, so under heavy loss it
  "mixes 'still settling' with 'diverged'".
- **EXP-0013 and EXP-0016:** `leader_terms` counts terms that had a leader. It
  cannot say how long the cluster had none.
- **EXP-0015:** how long the cut-off leader coexisted with the real one, the
  quantity CheckQuorum is meant to bound, was inferred from command outcomes,
  not measured.

## Decision

### What is measured, and when

1. **A timeline per run, from the typed trace.** After a run, `Timeline.of(run)`
   replays the trace's observations and faults into each node's state:
   - its last observed term and role;
   - whether it is up;
   - its applied index (reset by a recovery);
   - which side of a partition it is on.

   It samples that state at the end of every tick from 0 to the run's last
   tick, after all events of the tick. As with the existing metrics, this uses
   no trace text and no extra hooks in the simulation.
2. **Four series**, each a whole number per tick:
   - **`available`:** 1 when some up node is a leader that can commit, else 0.
     Such a leader:
     - can reach a majority of the cluster's members, counting itself and the
       up nodes on its side of the partition;
     - has a term at least as high as every up node it can reach.
   - **`leaders`:** up nodes that believe they lead. More than 1, or 1 while
     `available` is 0, means a stale leader exists.
   - **`term`:** the highest term any node has reached so far. It ends at
     `final_term`.
   - **`applied_spread`:** the highest applied index minus the lowest, among up
     nodes. It is 0 when every up node has applied the same number of entries.
3. **Three time metrics per run**, computed at full resolution:
   - **`unavailable_ticks`:** ticks with `available` = 0, from the first
     available tick to the end. Missing if the run never had an available
     leader.
   - **`stale_ticks`:** ticks in which some up node believes it leads but is not
     an available leader.
   - **`settled_tick`:** the first tick from which the same leader (node and
     term) stays available until the end. Missing if no leader is available at
     the end.

   With these, "settling" and "diverged" can be told apart. A run that is not
   converged but settled long before the horizon has a stable leader that has
   not finished replicating. A run with no `settled_tick` never stabilized.

### Where the results go

4. **The existing tables do not change.** `experiment PLAN`, the run CSV, the
   summary CSV, and the bar charts stay byte for byte as before. Adding columns
   to the run table would invalidate every committed dataset's regeneration
   check for no gain.
5. **Plans gain an optional directive, `series NAME`** (`chronos-experiment/1`
   stays; a plan without it means exactly what it meant before). For a plan
   with at least one `series` line, `report` also writes:
   - `NAME-timeline.csv`: one row per run, with the run's identity, its last
     tick, and the three time metrics, after a provenance line;
   - `NAME-series.csv`: one row per group, series, and sampled tick, with the
     number of runs that reached the tick and the mean (two decimals), minimum,
     and maximum, after a provenance line;
   - one line chart per series and per set of conditions, with one line per
     scenario.
6. **Sampling for output: every 10 ticks** (`SERIES_STEP`). The time metrics
   use every tick. The series table and the charts show every tenth, which is
   about 30–40 points per line, enough to see a shape. The CSV stays small
   enough to commit.
7. **`timeline PLAN`** prints the per-run timeline table without provenance, as
   `experiment PLAN` prints the run table. `verify` compares it on the smoke
   plan with a fixture.
8. **One execution per run.** The runner runs each scenario once and measures
   both the metrics and the timeline from the same finished run. Running twice
   would double the time and could hide a nondeterminism bug instead of
   exposing it.

### The chart

9. **`chronos.chart.LineChart`** draws `LineData`: a title, a subtitle, an axis
   label, and up to eight lines, each a label and points (x, y).
   - It uses the same self-contained rules as `BarChart`: AWT only, no other
     chronos package.
   - The eight colors are the Okabe–Ito palette, distinguishable with common
     color-vision deficiencies. Each line also has its own dash pattern, so it
     survives grayscale printing.
   - The legend lists the lines in plan order.
   - More than eight lines fail explicitly.

### Evidence

10. **Pre-registered experiments** use the new series on questions earlier
    experiments could not answer:
    - how long a stale leader lasts, with and without CheckQuorum, using the
      bound derived in EXP-0015 (at most 40 ticks after the cut);
    - how much of a lossy run has an available leader, per configuration, and
      whether the non-converged runs of the loss sweep had settled.

## Alternatives

- **New columns in the run table.** This is simpler for readers of one CSV. But
  six committed datasets would change format, and the regeneration check would
  have to compare subsets of columns.
- **Per-tick rows for every run.** For a 600-run plan, that is 240 000 rows:
  exact, but too large to commit or read. The time metrics keep per-run
  precision; the series table keeps the shape.
- **Sampling hooks inside the simulation.** Live sampling would avoid replaying
  the trace, but it would put measurement code in the deterministic engine. The
  trace already holds every fact.
- **One chart per series with a line per group.** EXP-0016 has 20 groups, which
  is unreadable in one chart. Splitting by conditions keeps each chart to a
  handful of lines that compare the arms.
- **`available` as "a leader of the newest term", ignoring partitions.** This is
  simpler, but a leader just cut off would count as available, and "available"
  should mean "a command could commit now".

## Consequences

- The `experiment` package gains `Series`, `TimeMetric`, and `Timeline`. The
  `chart` package gains `LineChart` and `LineData`. The architecture rules are
  unchanged.
- `available` is a model of availability with known blind spots:
  - it uses the partition's sides, not message loss, so a leader on the
    majority side whose messages are all being lost still counts;
  - it says a command *could* commit, not that one did.
- Old plans, datasets, and charts are unchanged. Only plans with `series` lines
  produce the new files.

## Validation

- **Timeline:** hand-built traces for each rule:
  - the end-of-tick state;
  - a crash removes a leader, and a recovery resets the applied index;
  - a partition makes a leader unavailable;
  - a stale leader counts in `leaders` but not in `available`;
  - a heal restores availability.
- **Time metrics:** exact values on hand-built traces, plus missing values.
- **Golden run:** the timeline of the `stale-leader prevote=on
  checkquorum=on` golden master, against the hand-checked trace. Expected:
  - available from t=31 (n1 leads term 1) to t=79;
  - unavailable from the cut at t=80 to t=103, which is 24 ticks;
  - available again from t=104, when n4 leads term 2;
  - n1 stale from t=80 until its step-down at t=111, which is 31 ticks;
  - settled at t=104.
- **Plan:** `series` parsing and formatting, and rejection of unknown names and
  repeats.
- **Line chart:** geometry, palette, the limit of eight lines, and an image
  without a display.
- **Report:**
  - a plan without `series` writes exactly the files it wrote before;
  - a plan with `series` writes the three new kinds of output.
- **Fixture:** `timeline` on the smoke plan, in `verify`.
- A mutation probe and the pre-registered experiments.

## Relationships

Extends [ADR-0011](0011-experiment-runner.md), whose limits ("no time series";
"the bar chart is the only chart type") it lifts for plans that ask. It uses the
scenarios of [ADR-0012](0012-prevote.md) and
[ADR-0013](0013-checkquorum.md).

## Implementation notes (2026-10-21)

The decision stands. Details the code (`fd2e3c6`, `bab51e7`) adds:

- **`Timeline` is a final class, not a record.** It keeps one array per series
  and a private `NodeState` per node during the replay, and exposes only
  `value(series, tick)` and `metric(...)`.
- **Validation:**
  - the trace must be in time order, end by the end tick, and name only
    members;
  - two available leaders at once fail loudly.
- **The runner groups timelines** in the order groups first appear, like the
  summary. A sample's `runs` counts the runs that reached the tick, because a
  delayed run ends later.
- **The report rejects a plan** with `series` lines and more than eight
  scenarios before anything runs.
- **An edge of `unavailable_ticks`,** found by EXP-0017: counting starts at the
  first available tick. A leader cut off in the tick it was elected was never
  available, so the leaderless stretch before the next leader is not counted
  (seed 14). The definition stays as decided; the record states the edge.
- **Results:**
  - [EXP-0017](../06-experiments/EXP-0017-stale-leader-time.md): stale leader
    90–99 ticks without CheckQuorum, about 30 with it;
  - [EXP-0018](../06-experiments/EXP-0018-availability-under-loss.md): with
    PreVote, an available leader at every tick after the first; EXP-0011's
    non-converged runs were settling.

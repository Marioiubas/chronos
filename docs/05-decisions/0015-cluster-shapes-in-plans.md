---
title: "ADR-0015 — Cluster size and Raft timing in plans (v1.4)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# ADR-0015 — Cluster size and Raft timing in plans (v1.4)

## Context

After v1.3 the owner chose two backlog candidates, "go ahead with the two
candidates" (2026-10-21):
- plans that vary Raft timing and cluster size, as v1.4;
- client retries with deduplication, as v1.5.

A plan varies seeds and network conditions only
([ADR-0011](0011-experiment-runner.md)). Every experiment so far therefore ran
one cluster: five nodes, election timeouts 20–40, heartbeat 8. Three results
depend on that choice:
- **EXP-0014 and EXP-0018:** PreVote kept one leader under loss. A follower
  must miss two or three heartbeats in a row before it times out. With a longer
  heartbeat, fewer misses would do.
- **EXP-0016:** CheckQuorum's cost under loss follows from about two round
  trips per 20-tick window. Its record names the limit: "a longer window, or
  more heartbeats per window, would lower the cost; plans cannot vary timing
  yet".
- **EXP-0002, EXP-0015, and EXP-0017:** every partition result is for five
  nodes.

A lab script's header already sets nodes and timing. One script per cluster
and arm could vary them today, but:
- the built-in demos (`raft`, `replicate`, the partitions, `stale-leader`)
  cannot vary them;
- the tables would hide the cluster inside the script's name.

## Decision

### The plan

1. **An optional directive, `cluster nodes=N timeout=MIN-MAX heartbeat=H`,**
   with the fields in that order, like `conditions`.
   - A plan may have any number of `cluster` lines, each different.
   - With none, every scenario runs on its own cluster and the plan means
     exactly what it meant before. `chronos-experiment/1` stays.
   - With at least one, every scenario runs on every listed cluster.
2. **The run order:** scenarios, then clusters, then conditions, then seeds.
3. **`ClusterShape`** (in `experiment`) holds the four values:
   - at least one node;
   - timing that `RaftConfig` accepts: `1 ≤ heartbeat < MIN ≤ MAX`.

   It replaces only the timing of a configuration, so a scenario's PreVote
   and CheckQuorum settings stay its own.
4. **Latency is not part of the shape.** It belongs to the network: the demos
   keep 2 ticks, and a script keeps its own. Timing can still be scaled against
   latency by changing the timeouts and the heartbeat.

### Scenarios

5. **`Scenario` gains two facts and one parameter:**
   - `shape()`: the cluster it runs when the plan names none;
   - `minimumNodes()`: the smallest cluster its schedule makes sense on;
   - `run(conditions, shape)` runs on the given cluster.

   Before anything runs, the runner checks every scenario against every
   cluster and fails on the first that is too small.
6. **The demos run on any size they make sense on.** Each keeps its schedule in
   absolute ticks.
   - **`raft`** (crash the leader, then re-elect) and **`replicate`** (crash a
     follower, then catch up) need at least 3 nodes, so that the survivors
     still form a majority.
   - **`stale-leader`** cuts the leader off alone. The other side holds the
     rest, so it needs at least 3 nodes.
   - **`partition-minority-leader`** and **`partition-majority-leader`** keep a
     two-node side: the leader and one other, or two others. The other side
     holds the rest, so a two-node side is a minority only from 5 nodes up.
     For 5 nodes, the sides are exactly the ones they were.
   - On 5 nodes with timeouts 20–40 and heartbeat 8, every demo runs exactly as
     before.
7. **A lab script** (`script:PATH`) on a cluster:
   - takes its nodes and timing from the cluster, and the seed and conditions
     from the run;
   - keeps its own latency, PreVote and CheckQuorum settings, actions, and end
     tick;
   - needs at least as many nodes as the highest node its actions name.

### Tables and charts

8. **Identity columns only when they vary.** A plan with `cluster` lines gets
   four more identity columns after `scenario`: `nodes`, `timeout_min`,
   `timeout_max`, and `heartbeat`. They appear in the run table, the summary's
   groups, the timeline table, and the series table. A plan without `cluster`
   lines writes byte for byte what it wrote before, so every committed dataset
   still regenerates.
9. **Charts are drawn once per cluster.** In a plan with `cluster` lines:
   - each `chart` line gives one bar chart per cluster, with that cluster's
     groups only, named `NAME-METRIC-n5-t20-40-h8.png`;
   - each line chart is for one series, one cluster, and one set of
     conditions: `NAME-SERIES-n5-t20-40-h8-j0-l100.png`;
   - each chart's subtitle names its cluster.

   One chart across all clusters would have too many bars (EXP-0016's 20 bars
   already needed a wider chart). It would also put lines of different
   clusters on one axis.
10. **A summary of the timeline table.** A plan with `series` lines also gets
    `NAME-timeline-summary.csv`: per group, the count, mean, minimum, and
    maximum of each time metric, made with the same summary code as the run
    table. EXP-0017 and EXP-0018 computed such means outside the tool. Their
    numbers can now be regenerated with the JDK alone.

### Evidence

11. **A pre-registered experiment (EXP-0019)** reruns the elections-only loss
    sweep on heartbeats 4, 8, and 12 at 5 nodes, and on 3 and 7 nodes at
    heartbeat 8. Its cluster of 5 nodes with heartbeat 8 is the control: it
    must reproduce EXP-0016's and EXP-0018's rows.

## Alternatives

- **One lab script per cluster and arm.** This needs no code: 20 scripts for
  EXP-0019. But the demos would stay fixed, the tables would not show the
  cluster, and 20 near-identical headers are easy to get wrong.
- **The cluster in the scenario's name** (such as `raft@n7-h12`). This needs no
  new columns, but the catalog would grow with every combination, and a column
  is easier to filter than a name.
- **Always write the four columns.** This makes one table format, but all eight
  committed datasets would change format and fail their regeneration check.
- **Latency in the shape.** This is a fuller model, but latency belongs to the
  network, and the demos' schedules were designed for 2 ticks. A later ADR can
  add it if an experiment needs it.
- **Partition sides that scale with size** (for example `(n − 1) / 2` nodes on
  the small side). A larger minority is a stronger test, but the two-node side
  keeps the demo's description true at every size. It also keeps commands
  aimed at the same nodes.
- **An upper bound on the nodes,** like `MAX_SEEDS`. A seed range is easy to
  mistype into millions of runs. A node count is not, and a large one is slow,
  not endless.

## Consequences

- `Scenario`'s interface changes: `run(conditions)` becomes
  `run(conditions, shape)`, and it gains `shape()` and `minimumNodes()`. The
  catalog's demos and scripts are its only implementations.
- `experiment` gains `ClusterShape`. The package rules do not change.
- The command-line demos and the laboratory do not change. Their clusters are
  still five nodes, or the script's header.
- Fault schedules stay in absolute ticks. On slower timing, a cluster may have
  no leader yet when a fault is due:
  - the partition and `stale-leader` demos then wait for one, as they already
    do (their `delay`);
  - `raft` crashes no one;
  - `replicate` sends its first command to n1, which rejects it.

  A result on such a cluster describes that schedule, not the same story told
  more slowly.
- Bar and line charts for plans with `cluster` lines have new file names. The
  charts of plans without them are unchanged.

## Validation

- **Shape:** validation, the timing it gives a configuration (PreVote and
  CheckQuorum kept), and its name in files.
- **Plan:** `cluster` parsing and formatting, run order, and rejection of
  repeats and malformed lines.
- **Runner:**
  - a plan without `cluster` lines gives exactly the earlier tables;
  - with them, the extra columns are in the right places in all four tables;
  - a cluster too small for a scenario fails before any run.
- **Scenarios:**
  - each demo on its default shape equals its golden master;
  - runs on 3 and 7 nodes have the right member count, sides, and targets;
  - a demo on too few nodes fails explicitly;
  - a script takes the shape's nodes and timing and keeps its own latency and
    options.
- **Report:** the per-cluster charts, the timeline summary, and the files of a
  plan without `cluster` lines unchanged.
- **Regeneration:** every committed plan regenerates its datasets. The new
  timeline summaries of EXP-0017 and EXP-0018 are checked against the means in
  their records.
- A mutation probe and EXP-0019.

## Relationships

Extends [ADR-0011](0011-experiment-runner.md) (plans) and
[ADR-0014](0014-time-series-metrics.md) (timelines). It uses the scenarios of
[ADR-0012](0012-prevote.md) and [ADR-0013](0013-checkquorum.md). The lab
script format of [ADR-0010](0010-swing-laboratory.md) is unchanged.

## Implementation notes (2026-10-21)

The decision stands. Details the code (`ba5dca3`) adds:

- **`RunSpec` carries an `Optional<ClusterShape>`.** Empty means "the
  scenario's own", so the runner, not the plan, decides what that is.
- **Two column lists, decided in one place.** `ExperimentRunner.runColumns(plan)`
  and `groupColumns(plan)` insert `ClusterShape.COLUMNS` after `scenario` only
  when the plan has `cluster` lines. `summarize` and the new
  `summarizeTimelines` take the plan for that reason.
- **Charts find rows by column name.** `ResultTable.rowsWhere(cells)` selects a
  cluster's groups or samples, so neither chart depends on where a column is.
- **`requireRunnable`** replaces `requireKnown`: it checks names and sizes.
  `ScenarioCatalog.runnerFor` calls it, so `load` fails before any run.
- **Demo sizes:** `RaftScenario.cluster(name, nodes, minimum, config,
  conditions)` builds and checks every demo's cluster. A script's minimum is the
  highest node its actions name (`LabScript.minimumNodes`).
- **A packaged fixture** (`experiment-clusters.plan`) runs two demos and the lab
  script on two clusters in `verify`.
- **The timeline summary was checked against earlier records:** regenerated for
  EXP-0017 and EXP-0018, it gives exactly the means their records computed
  outside the tool (EXP-0017's `settled_tick` is recorded relative to the cut,
  80 ticks lower).
- **Result:** [EXP-0019](../06-experiments/EXP-0019-timing-and-size.md). Its
  control cluster reproduced EXP-0016's and EXP-0018's rows. PreVote's and
  CheckQuorum's earlier results hold for heartbeat 8 and depend strongly on
  the heartbeat.

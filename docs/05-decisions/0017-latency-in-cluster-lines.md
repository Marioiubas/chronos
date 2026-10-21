---
title: "ADR-0017 — Latency in cluster lines (v1.6)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# ADR-0017 — Latency in cluster lines (v1.6)

## Context

After v1.5 the owner chose two candidates, "lets go for both candidates"
(2026-10-21):
- timing beyond the heartbeat ratio, as v1.6;
- read-only queries with several clients, as v1.7.

EXP-0019 found that PreVote's and CheckQuorum's results depend strongly on the
heartbeat. Its record names its limit: "one timeout range (20–40) and one
latency (2 ticks); the heartbeat changes the ratio, not the absolute window".
So it cannot say whether a result depends on the window's *length* in ticks or
on *ratios*: heartbeat to minimum timeout, and latency to both.

A run's timing is set by a few lengths in ticks:
- the minimum and maximum election timeout;
- the heartbeat;
- the latency of every link (plus jitter, which the loss sweeps set to 0);
- the run's length.

Doubling all of them describes the same cluster in a smaller time unit. Only
then does the window change length while every ratio stays. Plans can already
double the timeouts and the heartbeat ([ADR-0015](0015-cluster-shapes-in-plans.md)),
but not the latency: ADR-0015 kept it out of the shape ("A later ADR can add it
if an experiment needs it"). This experiment needs it.

## Decision

### The plan

1. **An optional fourth field in `cluster` lines:**
   `cluster nodes=N timeout=MIN-MAX heartbeat=H latency=L`, after the heartbeat.
   `L` is at least 1 tick, like every link's latency.
2. **All or none.** In a plan, either every `cluster` line names a latency or
   none does. A plan that mixes them fails when it is read. A line then means
   the same latency for every scenario.
3. **Without latency, nothing changes.** Each scenario keeps its own latency:
   2 ticks for the demos, the header's for a lab script. Every committed plan
   and dataset stays as it is.
4. **`ClusterShape` gains an optional latency.** It replaces the latency of the
   full mesh a scenario builds, as the timing replaces a configuration's.
   Jitter still adds to it, per message ([ADR-0007](0007-seeded-variability.md)).

### Scenarios

5. **The demos build their mesh with the cluster's latency.** Their schedules
   stay in absolute ticks, as ADR-0015 decided for timing. The schedules were
   designed for 2 ticks. On another latency a demo runs the same schedule, and
   its result describes that schedule.
6. **A lab script** on a cluster with a latency takes it instead of its
   header's. It keeps its PreVote and CheckQuorum settings, its actions, and its
   end.

### Tables and charts

7. **A fifth identity column, `latency`, after `heartbeat`,** only in plans
   whose `cluster` lines name it. It is in all four tables, as the other cluster
   columns are (ADR-0015, item 8).
8. **File names and captions.** A cluster with a latency is tagged
   `n5-t20-40-h8-lat2` in chart file names: `l` already names the loss
   (`-j0-l100`). Chart subtitles show the cluster as its plan line.

### Evidence

9. **A pre-registered experiment (EXP-0021)** on five nodes under loss:
   - every length doubled at once (timeouts 40–80, heartbeat 16, latency 4, over
     twice the run length), against EXP-0019's control cluster;
   - the latency doubled alone;
   - a longer minimum timeout at the same heartbeat (40–80 with heartbeat 8).

   Its control, the cluster of EXP-0019 with `latency=2`, must reproduce
   EXP-0019's rows.

## Alternatives

- **Latency in `conditions` lines,** beside jitter and loss. Latency is a
  network property, so this fits ADR-0015's own argument. But conditions are
  crossed with clusters: an experiment that scales timing and latency together
  would also run every latency with every timing. A cluster line names exactly
  the combinations it wants. A cluster line already describes the mesh (its
  nodes), so its links' latency fits there too.
- **Each line's own choice, with the column filled in from the scenario.** The
  column would still show what ran, but one line would mean 2 ticks for a demo
  and something else for a script. All-or-none keeps a line's meaning fixed.
- **Always write a `latency` column** when there are `cluster` lines. EXP-0019's
  plan would write a new column, and its datasets would fail their regeneration
  check.
- **A run length that scales with the timing** (an end in timeouts rather than
  ticks). A script's end would then mean different things on different
  clusters. EXP-0021 uses scripts with a longer end instead, which is explicit.
- **Scale the demos' schedules with the timing.** Every demo would need a time
  unit, and their golden masters would only hold on one. ADR-0015 kept
  schedules in ticks; so does this ADR.

## Consequences

- `ClusterShape` gains a component, and plan parsing a rule. The runner and the
  report take the cluster columns from the shape.
- The demos' scenario functions take a latency.
- Charts of clusters with a latency have the new tag. Every other file name is
  unchanged.
- The laboratory and lab scripts do not change: a script's header already sets
  its latency.

## Validation

- **Shape:** parsing and formatting with and without latency, rejecting
  latency 0 and a misplaced field, and the tag.
- **Plan:** the all-or-none rule, and formatting that round-trips.
- **Runner:** the latency column in all four tables; a cluster whose latency
  equals a scenario's own gives exactly the rows of the same cluster without
  it.
- **Scenarios:** each demo kind and a script use the cluster's latency, and
  keep their own without one.
- **Report:** the tag in chart names and the caption.
- **Regeneration:** every committed plan regenerates its datasets.
- A mutation probe and EXP-0021.

## Relationships

Extends [ADR-0015](0015-cluster-shapes-in-plans.md) (cluster lines) and uses
the network of [ADR-0006](0006-virtual-network-model.md) and
[ADR-0007](0007-seeded-variability.md). Motivated by
[EXP-0019](../06-experiments/EXP-0019-timing-and-size.md)'s limits.

## Implementation notes (2026-10-21)

The decision stands. Details the code (`1214867`) adds:

- **`ClusterShape`** carries an `OptionalLong latency`. The four-number
  constructor means "no latency", so v1.4's call sites did not change.
  `latencyOr(own)` names the fallback once; `columns()` and `cells()` add the
  fifth column only when a latency is present.
- **The all-or-none rule** is in `ExperimentPlan`'s constructor, and
  `ExperimentPlan.clusterColumns()` is the one place that says which identity
  columns a plan's clusters add.
- **`RaftScenario.LATENCY`** (2) is the demos' own latency. Each demo's `run`
  and `RaftScenario.cluster` take a latency after the node count; the client's
  links use it too.
- **A limit found by a test:** the `client` demo crashes the leader one tick
  after a majority stores the third command. With latency 1 the
  acknowledgements arrive at that tick and are delivered first, because they
  were scheduled earlier, so the leader commits and answers before it crashes.
  The demo was designed for 2 ticks (item 5) and stays as it is;
  `ClientScenarioTest.theCrashRuleNeedsTwoTicksOfLatency` pins the behavior.
- **A packaged fixture** (`experiment-latency.plan`) runs three scenarios on
  latencies 1 and 4 in `verify`.
- **Result:** [EXP-0021](../06-experiments/EXP-0021-window-and-ratios.md).
  Doubling every length changed no mean beyond its tolerance, latency delayed
  elections without changing CheckQuorum's step-downs, and a 40-tick window at
  heartbeat 8 behaved like EXP-0019's heartbeat 4.

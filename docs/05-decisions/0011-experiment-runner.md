---
title: "ADR-0011 — Experiment runner, revision-bound datasets, and charts (v1.0)"
type: adr
status: accepted
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# ADR-0011 — Experiment runner, revision-bound datasets, and charts (v1.0)

## Context

The v1.0 row of the [roadmap](../01-project/roadmap.md) asks for "a repeatable
experiment runner, replay, charts, presentation", with the exit evidence
"revision-bound datasets and reproducible analyses".

So far, experiments have been ad hoc:
- EXP-0002's 80 runs were a shell loop over the packaged JAR, and its tables
  were counted by hand from the summary lines;
- results in experiment records name a revision, but the code that ran is not
  bound to the numbers in a machine-checkable way.

Replay already exists: lab scripts (ADR-0010) and seeded demos rerun exactly.

## Decision

### Experiments as data

1. **Plan format `chronos-experiment/1`**, one directive per line:

   ```text
   # chronos-experiment/1 name=majority-partition
   scenario partition-minority-leader
   scenario partition-majority-leader
   seeds 1-20
   conditions jitter=0 loss=0
   conditions jitter=2 loss=50
   chart accepted_not_applied
   ```

   - The runs are every scenario × every conditions line × every seed, in that
     order (scenarios and conditions as listed, seeds ascending).
   - Each run is independent: a fresh cluster.
   - The seed always comes from `seeds`; conditions lines give jitter and loss.
2. **Scenarios behind one interface.** `chronos.experiment.Scenario` has a name
   and `run(NetworkConditions)`, which returns the finished `RaftCluster` and its
   event count.
   - The application provides the catalog: `raft`, `replicate`,
     `partition-minority-leader`, `partition-majority-leader`, and
     `script:PATH`. The last is a lab script whose setup's conditions are
     replaced by the run's.
   - The interface lives where it is consumed (`experiment`), and the
     implementations live in `app`, which already owns the scenarios.
3. **Metrics** are computed from the trace and the final cluster, never from
   text. Every metric is a whole number in ticks or counts:
   - `events`, `sent`, `delivered`, `dropped`;
   - `first_leader_tick` (empty when no leader was ever observed), `leader_terms`,
     `final_term`;
   - `commands`, `rejected`, `accepted`, `applied`, and `accepted_not_applied`
     (accepted by a leader but never applied anywhere);
   - `converged` (1 or 0) and `violations` (both monitors).

   A metric is an enum constant with a name and an extractor, so plans and charts
   are checked against the list. Ticks are not seconds, and nothing here is a
   performance benchmark.

### Results

4. **Tables.** `experiment PLAN` prints one CSV row per run: plan columns
   (`scenario`, `seed`, `jitter`, `loss`) and then every metric. The output is
   deterministic, so `verify` compares a small fixture plan's output with a
   fixture.
5. **Summaries.** Each group (scenario × conditions) reports its run count and,
   per metric, the count of present values, mean (2 decimals), minimum, and
   maximum.
6. **Revision binding.**
   - `build` writes two manifest attributes. `Chronos-Revision` is the commit,
     read from `.git` files with no git process (`unknown` if unavailable).
     `Chronos-Source-Digest` is the SHA-256 over the sorted paths and contents
     of `src/main/java`.
   - `report PLAN DIR` writes `NAME-runs.csv` and `NAME-summary.csv`, each
     starting with a provenance line: experiment, run count, revision, source
     digest, Java version. It also writes one PNG per `chart` line.
   - The digest identifies the code exactly, even in an uncommitted tree.
7. **Committed datasets.** The run and summary CSVs of recorded experiments are
   committed under `docs/06-experiments/data/` as evidence, exactly as produced
   at a clean revision.
   - Regenerating them at that revision must reproduce identical rows. The
     provenance line differs only if the Java version does.
   - Chart PNGs are not committed: they are binary, and their rendering depends
     on the machine.

### Charts

8. **`chronos.chart`** is a small Java2D package that knows nothing about Raft.
   - It draws a bar chart (mean per group, with a min–max whisker) from its own
     `ChartData` records into a `BufferedImage`, headlessly.
   - It may use AWT. It may not use `simulation`, `network`, `consensus`,
     `experiment`, `visualization`, `ui`, or `app`, nor threads, I/O, wall time,
     randomness, or hash order.
   - `app` converts summaries into `ChartData`.

### Presentation

9. **Presentation materials live in `docs/10-presentation/`.**
   - A deck outline with speaker notes, every figure produced by a command
     (`render`, `report`), a live-demo plan with a headless fallback, and a
     rehearsal checklist.
   - Generated figures are regenerated, not committed.
   - The materials are drafts for the student to rehearse and change. They are
     not evidence of understanding.

## Alternatives

- **Keep shell loops.** Zero code, but no tested metric definitions, no
  provenance, and counting by hand.
- **One runner thread per run.** Faster on many cores, but it would need
  concurrency in the runner, and runs take milliseconds. Rejected: sequential and
  deterministic.
- **JSON for plans and results.** The JDK has no JSON parser. Line formats like
  the scripts' are enough and readable.
- **Run git to get the revision.** It would detect a dirty tree, but the build
  would depend on an external program. The source digest covers what matters.
- **A charting library.** Excluded by ADR-0005. Java2D bar charts are about 100
  lines.

## Consequences

- Two new packages, each with checked rules: `experiment` (deterministic) and
  `chart` (AWT, self-contained).
- `RaftCluster` gains `converged()`, moved from the application report so that
  metrics and reports share one definition.
- Experiment records cite dataset files instead of hand-counted tables, and the
  first dataset is EXP-0002 re-run through the runner.
- Limits:
  - Plans vary seeds and network conditions, not Raft timing or topology.
  - Metrics are end-of-run summaries, with no time series.
  - The bar chart is the only chart type.

## Validation

- **Plan:** round trip; malformed plans rejected with line numbers; unknown
  scenarios and metrics rejected.
- **Metrics:** each against a hand-built run with known counts, including
  missing values.
- **Runner:** order, independence (a run's row does not depend on its
  neighbors), and repeatability.
- **Consistency:** EXP-0002 through the runner must agree with the earlier shell
  sweep on every reported count.
- **Summaries and CSV:** exact text for a small table, including quoting.
- **Charts:** pixels at bar positions, axis range, headless rendering.
- **Provenance:** the digest is stable for unchanged sources and changes when a
  source byte changes; revision reading works for a branch, a detached head, and
  a missing `.git`.
- **Packaged:** an experiment fixture checked by `verify`.
- **A mutation probe** over the new packages.

## Relationships

Builds on [ADR-0010](0010-swing-laboratory.md), [ADR-0009](0009-replication-recovery-partitions.md),
and [ADR-0005](0005-jdk-only-project.md). Methodology:
[experiment methodology](../06-experiments/methodology.md).

## Implementation notes (2026-10-20)

The decision stands. Details the code (`589324a`, `92c9955`, `3a7d8c8`) adds:

- **Scenario adapters are one record.** `ScenarioCatalog.Named` holds a name and
  a function from conditions to a run. Each demo and each `script:PATH` is one
  lambda, not a class. Script paths resolve against the plan file's directory.
- **Metric definitions.**
  - `final_term` is the highest term any node reached, not the last one
    observed: a recovered node can be observed last with an old term.
  - `accepted` and `applied` key entries by (index, term, command), so equal
    commands at different positions count twice.
  - `leader_terms` reuses `RaftInvariants.leaders`, the same definition the
    monitors use.
  - `converged` is a snapshot at the horizon (EXP-0011 shows it can be 0 while
    an election settles).
- **Revision reading** handles a branch (loose or packed ref), a detached head,
  a linked worktree (`gitdir:` with an absolute or relative path, plus
  `commondir`), and a missing or unreadable `.git` (`unknown`). It was checked
  by hand in a scratch clone (EXP-0012).
- **`Provenance.of(attributes)`** makes the manifest reading testable. A missing
  attribute is `unknown`.
- **The mutation probe removed code** that changed no output for any value the
  app can produce: a whole-number branch in `BarChart.number`, and a
  floating-point tolerance (with an unreachable step) in `niceCeiling`.
- **Presentation figures** come from three lab scripts in
  `docs/10-presentation/figures/`. They are exactly what the live demo's button
  presses record, and a test keeps them, and the committed plans, parseable.

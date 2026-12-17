---
title: "2026-12-17 — R23: the experiment runner in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R23: the experiment runner in Rust

## Intent

R23 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). R22 brought every
demo and demo option to Rust. R23 ports the commands that run them in bulk:

- `experiment PLAN`, which writes one CSV row per run
  ([ADR-0011](../05-decisions/0011-experiment-runner.md));
- `timeline PLAN`, which writes the time metrics of every run
  ([ADR-0014](../05-decisions/0014-time-series-metrics.md)).

The milestone also ports the plan features that later versions added:

- cluster lines ([ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md),
  [ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md));
- the `metrics` groups of each version;
- v1.14's `series confirmed` and v1.20's `series committing`, which change
  no demo and so waited for this milestone.

The parity targets are Java's `experiment` and `timeline` fixtures from
`tools/Chronos.java verify`, and the committed datasets in
`docs/06-experiments/data/`.

Plans can also name lab scripts as scenarios (`scenario script:FILE`). Those
need the laboratory's headless session, which is not ported, so Rust refuses
them as unported (status 2). `report` stays unported too. Its CSVs could match
Java's, but it also draws PNG charts with AWT and `ImageIO`, and byte-identical
PNGs from a standard-library-only Rust encoder would need a decision first.

## Changes and rationale

- **Metrics**, in the new `rust/src/experiment/metric.rs`:
  - The 18 groups (`run`, then one per `metrics` line).
  - The 69 metrics, in the order of Java's `Metric` enum, which is also the
    order of a plan's columns. A macro keeps each metric's column and group on
    one line.
  - `Metric::parse` refuses an unknown name with Java's message.
- **Run metrics**, in the new `rust/src/experiment/run_metrics.rs`: the port
  of Java's `RunMetrics`. One pass over a finished run's trace computes every
  metric. Each count follows Java's definition:
  - catch-up ticks and messages between regions;
  - reordered client writes;
  - the disk counts (syncs, writes lost, votes granted twice, terms led
    twice, lost commits, halts);
  - the clock counts (lease overlaps, clock spread with Java's rounded-up
    division, and the first leader's rank).
- **Tables**, in the new `rust/src/experiment/table.rs`: `ResultTable`, with
  Java's checks, RFC 4180 quoting, and summaries.
  - `two_decimals` writes a mean as Java's `%.2f` does: it rounds the
    shortest decimal digits of the double half up. Rust's `{:.2}` rounds the
    binary value instead, so 0.125 gives "0.12" in Rust and "0.13" in Java.
  - `describe` refuses a cell that is not a whole number with Java's
    `NumberFormatException` text.
- **Cluster shapes**, in the new `rust/src/experiment/cluster.rs`:
  `ClusterShape` covers nodes and timing, then the optional fields in their
  required order:

  ```text
  latency, regions, far, bandwidth, snapshot, chunk, expiry, maxsessions,
  disk, persist, torn
  ```

  It has Java's checks and messages, and its own text, tag, columns, and
  cells.
- **Plans**, in the new `rust/src/experiment/plan.rs`: `ExperimentPlan` and
  `Variation`.
  - Parsing keeps Java's line numbers, its order of checks, and its messages.
  - Every "all lines or none" rule is checked, for drift, latency, regions,
    bandwidth, snapshot, chunk, expiry, and disk.
  - Runs come in Java's order: scenario, then cluster, then conditions, then
    seed.
- **The runner**, in the new `rust/src/experiment/runner.rs`:
  - Scenarios are boxed closures that build a finished cluster.
  - Unknown scenarios are refused with the full list of known names.
  - A scenario is refused on a cluster smaller than it needs, and so is a
    session bound for a scenario that registers no clients.
  - Per-run metrics, summaries, timelines, and the series sampled every 10
    ticks.
- **The timeline**, in `rust/src/experiment/timeline.rs`:
  - `Series` and `TimeMetric` gain their columns and `parse`.
  - **A gap from R22 was fixed.** Java's ADR-0038 rule says that two
    available leaders are not a failure once a server has lost writes in a
    crash: then neither leader is available at that tick. R22 ported the disk
    but not this rule, and R23 adds it.
- **The catalog**, in the new `rust/src/app/catalog.rs`: the port of Java's
  `ScenarioCatalog`, 504 names.
  - Every demo, variant, and configuration flag combination is listed, in
    Java's order.
  - The drift scenarios exist only with `prevote` or `leasevote`, as in
    Java.
  - The partition scenarios need five servers; the handover variants need
    their own minimums.
  - `drift.rs` and `readers.rs` expose the rates and modes the catalog lists.
- **The commands**, in `rust/src/app/experiments.rs` and `rust/src/main.rs`:
  - The plan file is read with Java's three refusal messages: a file that is
    missing or unreadable, a directory, and invalid UTF-8.
  - A load error exits 2 with the usage. A run failure exits 1.
  - `experiment` prints the runs' CSV; `timeline` prints the timeline CSV.
- **A seed range ending at `Long.MAX_VALUE`.** Java's loop
  `for (seed = from; seed <= to; seed++)` wraps there to `Long.MIN_VALUE`.
  That seed is still `<= to` and fails the ascending check, so Java refuses
  the plan. The sweep found that Rust accepted it. `parse_seeds` now runs the
  same loop with a wrapping increment, and a unit test pins the behaviour.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixtures:** all twenty `experiment` and `timeline` fixtures whose plans
  name no lab script are identical. The four with lab scripts are refused as
  unported:
  - `experiment-smoke`;
  - `experiment-smoke-timeline`;
  - `experiment-clusters`;
  - `experiment-latency`.
- **The committed datasets:** every plan in `docs/06-experiments/data/` that
  names no lab script was run by Rust and by the jar.
  - That is 70 command lines (`experiment` and `timeline`), all identical.
  - Of these, the 47 that have a committed `-runs.csv` or `-timeline.csv` also
    equal the committed file once its provenance line is removed.
- **`cargo test --release` in `rust/`:** 421 unit tests, 15 of them new, and
  72 parity tests, 2 of them new.
  - The unit tests come from Java's `ResultTableTest`, `ClusterShapeTest`,
    and `ExperimentPlanTest`. They cover:
    - CSV quoting, summaries, and row selection;
    - `two_decimals` on the cases where the two roundings differ;
    - cluster text and refusals;
    - plan parsing, run order, and drift rules;
    - session bounds and the seed range that ends at `Long.MAX_VALUE`;
    - every metric parsing from its own column.
  - The parity tests are the twenty fixtures, plus the refusal of script plans
    and of `report`.
- **Mutation probes:** in a scratch copy with the fixtures linked in, each
  change was made and then the code restored. The unmutated copy fails no
  test.

  | Mutation | Failing tests |
  |---|---|
  | Rust's `{:.2}` in place of Java's rounding | 1 |
  | A timeline window one tick longer | 1 |
  | Clock spread rounded down | 1 |
  | A seed range at `Long.MAX_VALUE` accepted | 1 |

- **Not shown by any run:** the ADR-0038 lost-writes rule in the timeline.
  - Turning it off changed no output, either on the committed disk datasets
    or on a search of 30,400 power-loss runs with torn, unsynced writes. 642
    of those runs led a term twice, but none had two leaders available at the
    same tick.
  - Java's tests do not reach it either.
  - It is ported line for line from Java's `Timeline` and stays unverified by
    a run.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** 241 lines, no mismatches; see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff23.sh` ran the binary built from the committed source, after the seed fix,
against `build/chronos.jar` (Temurin 25.0.5.1). Result: **241 lines compared,
0 mismatches**. Each line compares stdout, stderr, and the exit code.

The lines cover:

- **Every scenario in the catalog.** All 504 scenarios, in fourteen plans of
  one family each. Each plan has seed 1, two conditions (none, and jitter 2
  with loss 100), every `metrics` group, and four series. Each plan runs under
  `experiment` and under `timeline`: 28 lines.
- **Cluster variants.** Thirteen representative scenarios on seeds 1 and 2,
  with every metrics group: 16 lines. The variants are:
  - three sizes and timings;
  - two latencies;
  - regions (`abbaa` and `aaaaa`);
  - bandwidth with snapshot and chunk;
  - disk with `persist=later torn=on`;
  - two expiries;
  - a three-server cluster;
  - drift in the conditions.
- **Session bounds and cluster size:** a session bound with registering
  scenarios, the same bound refused for `raft`, and a too-small cluster for a
  partition scenario: 6 lines.
- **Malformed plans:** 41, each under both commands: 82 lines. They cover:
  - missing lines, a bad header, and bad names;
  - repeated scenarios, seeds, conditions, charts, series, metrics lines, and
    clusters;
  - bad seed ranges and numbers;
  - out-of-range jitter and loss;
  - unknown metrics, series, directives, and scenarios;
  - a chart without its metrics line;
  - each cluster "all or none" and ordering rule;
  - invalid UTF-8.
- **Unreadable plans:** a missing plan file and a directory: 4 lines.
- **Seed edge cases:** 7 lines, including ranges at `Long.MAX_VALUE` and the
  1000-seed limit.
- **The committed datasets:** every plan in `docs/06-experiments/data/` without
  a lab script, under both commands: 70 lines.
- **The fixtures:** the twenty `verify` fixtures without lab scripts: 20
  lines.
- **Argument errors:** no plan and two plans, for each command: 4 lines.
- **Unported refusals:** two script plans, each refused with status 2 and the
  unported message, under both commands: 4 lines.

## Limitations

- `report` is refused as unported. Its PNG charts need a decision, which may
  need an ADR: reproduce Java's AWT drawing and `ImageIO` PNG encoding byte for
  byte, compare charts by pixels, or have Rust write only the CSVs.
- Plans with lab scripts are refused until the laboratory's headless session
  and scripts are ported.
- Finite seeded runs are evidence, not proof. Matching Java's output shows that
  the port behaves as the Java program does on these runs. It does not show
  that either program is correct.

## AI assistance

Claude ported the code and tests, ran the checks above, and wrote this entry.
The owner authorized continuing the R series without asking before each
milestone.

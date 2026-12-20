---
title: "ADR-0049 — Bounded fault exploration, minimization, and a fault benchmark suite (I5)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0049 — Bounded fault exploration, minimization, and a fault benchmark suite (I5)

## Context

[ADR-0045](0045-intelligenceos-reliability-engine.md) set milestone I5: bounded
fault exploration, counterexample minimization, and a seeded fault benchmark
suite with committed results. The
[integration document](../../CHRONOS_STARTUP_INTEGRATION.md) (section 5) asks
for:

- seeds × fault schedules × topologies × policies, each run independent and
  replayable;
- a saved counterexample for each failure;
- minimization while the failure persists: fewer faults, then earlier ticks,
  then fewer nodes;
- a benchmark that measures how often the model finds a violation and how many
  runs that takes, never hardware speed.

What already exists:

- **One run is one `chronos-scenario/1` file** ([ADR-0046](0046-scenario-interface-and-reports.md),
  [ADR-0047](0047-computemesh-model.md)). `scenario` runs it and writes a
  bundle that `verify-evidence` checks.
- **The two models differ in where the faults are.**
  - A ComputeMesh scenario lists its faults, workload, horizon, and cluster
    explicitly.
  - A Raft scenario names one of the catalog's scenarios, whose fault schedule
    is fixed in code. Only its seed, conditions (jitter, loss, drift), and
    cluster line vary.
- **A failure becomes a regression contract** with `contract`
  ([ADR-0048](0048-codeproof-acceptance-reports.md)).

## Decision

### 1. A space file, `chronos-space/1`

A space is one JSON object:

```json
{
  "schema": "chronos-space/1",
  "name": "computemesh-power",
  "base": { "model": "computemesh-1.2.1", "scenario": "power-loss", "conditions": {"jitter": 0, "loss": 0}, "...": "..." },
  "seeds": {"from": 1, "to": 20},
  "axes": [
    {"name": "sync", "path": "cluster.sync", "values": ["normal", "full"]}
  ],
  "target": "hypotheses",
  "keep": 1,
  "description": "..."
}
```

- **`base`** is a scenario object without `schema`, `name`, or `seed`, which
  the space supplies.
- **`seeds`** is an inclusive range of non-negative seeds.
- **`axes`** are applied in order. Each axis replaces the value at a dotted
  `path` in the base, such as `cluster.sync`, `conditions.loss`, `cluster` (a
  Raft cluster line), or `faults`. The parent of the last key must be an
  object.
  - `labels` name the values in the tables. They are required when a value is
    an array or an object. Otherwise a value's own text is its label.
- **`target`** is what counts as found:
  - `invariants`: any invariant violation;
  - `hypotheses`: any hypothesis violation;
  - `check:ID`: a violation of that check.
- **`keep`** is how many found runs per cell are saved as scenario files
  (default 1, at most 100).
- **Bounds:** at most 10,000 runs, and at most 8 axes of 64 values each. Every
  generated scenario is checked by the scenario reader before anything runs,
  so a space with one invalid run is refused whole.

Runs are numbered from 1 in a fixed order: the first axis outermost, then each
later axis, then the seeds innermost. Run `k` is named `<space>-r<k>`, with `k`
zero-padded to the width of the largest index.

### 2. `explore SPACE DIR`

`explore` runs every run of the space in memory and writes a bundle,
`DIR/NAME-explore-evidence.json`, with these files:

- **`NAME-runs.csv`** (`exploration-runs-table`): one row per run, with these
  columns:
  - `run`, `seed`, and one column per axis (its label);
  - `verdict`, `invariant_violations`, `hypothesis_violations`, and `found`
    (0 or 1);
  - `failing_checks`: the ids of the checks with violations, separated by `;`;
  - `trace_sha256`.
- **`NAME-cells.csv`** (`exploration-cells-table`): one row per combination of
  axis values, with these columns:
  - `runs`, `found`, and `found_share` (two decimals);
  - `first_found_seed`, and `runs_to_first_found`, the position of that seed
    in the range;
  - `failing_checks`: each failing check with the number of runs in which it
    failed, such as `h2-acknowledged-result-published:7`.

  These columns are the benchmark's measures.
- **`NAME-rK.json`** (`scenario-file`), in `DIR` itself, since a bundle holds
  plain names only: the first `keep` found runs of
  each cell, as scenario files that `scenario`, `minimize`, and `contract`
  take.

Each table starts with the build's provenance line, as every table does. The
manifest records the space file's text and SHA-256 as its identity, and
`verify-evidence` checks the bundle. A `scenario-file` artifact must parse as a
`chronos-scenario/1` file.

`explore` exits 0 whatever it finds: finding a violation is its purpose. It
prints, for each cell, how many runs found the target. A space whose base names
a lab script reads the script relative to the space file.

### 3. `minimize SCENARIO DIR [check=ID]`

`minimize` shrinks one scenario while one check keeps failing:

- The **target** is `check=ID`, or else the first check in the report with
  violations, with invariants before hypotheses. A scenario whose target does
  not fail is refused.
- **A candidate is kept** when its run, with the same seed, still has a
  violation of the target check. A candidate the scenario reader refuses is
  recorded as `invalid` and skipped.
- **The passes run in a fixed order, repeated until a full round keeps
  nothing.** The integration document's order applies: fewer faults, earlier
  ticks, smaller sizes.
  - ComputeMesh:
    1. remove one fault, each in turn;
    2. remove one workload entry;
    3. move each fault earlier;
    4. reduce each submit's tasks;
    5. shorten the horizon, to no less than one tick after the last event;
    6. reduce the workers;
    7. reduce loss and jitter.
  - Raft:
    1. reduce loss, jitter, and drift (drift is removed at 0);
    2. remove each token of the cluster line;
    3. reduce each whole-number value in it, such as `nodes=5` or `disk=8`.

    The catalog scenario's own faults are fixed in code and are not reduced.
- **Reducing a number** tries the lower bound first, then half the value,
  then one less. It moves to the first that keeps the failure, until none
  does.
- **The budget** is 2,000 candidate runs. When it is spent, the best scenario
  so far is written, and the log says the budget ran out.
- **The seed never changes.** A minimized scenario is a smaller schedule for
  the same seed. It is not the smallest one possible, and not a proof that
  every part left is needed.

It writes:

- `DIR/NAME-min.json`, the minimized scenario, named `NAME-min`, with a
  description that names the original and the target;
- `DIR/NAME-min-minimize-evidence.json`, a bundle holding:
  - `NAME-min-steps.csv` (`minimize-steps-table`), one row per candidate:
    `step`, `pass`, `change`, `result` (`kept`, `rejected`, or `invalid`), and
    `target_violations`;
  - the minimized scenario file;
- the minimized scenario's own `scenario` bundle in `DIR`, so that `contract`
  and `accept` can take it at once.

It prints the size before and after: faults, workload tasks, horizon, workers,
and cluster tokens.

### 4. The fault benchmark suite

- **Spaces** are committed in `rust/benchmarks/`. Their results are committed
  in `rust/benchmarks/results/`: the bundle of each `explore`, regenerated at a
  clean revision.
- **A test reruns every space** and compares each table's body (everything
  after the provenance line) with the committed table, byte for byte.
- **The suite has positive and control spaces:**
  - spaces where the model's known failures should be found (EXP-0042's torn
    writes; EXP-0044's hypotheses);
  - control spaces where nothing should be found (lossy PreVote elections;
    ComputeMesh faults with full sync).
- **A benchmark measures** how often a space finds its target, and after how
  many seeds. It is a property of the model, the schedule, and the seeds, not
  of any hardware. Wall time is never recorded.

## Alternatives considered

- **Random schedule generation inside Chronos** (drawing fault ticks from a
  seed). A space file lists its schedules explicitly, so each run's schedule is
  in its scenario file and the space is reviewable. Random schedules can be
  added later as a generator that writes space files. Deferred.
- **Change the seed while minimizing.** A different seed is a different
  execution, not a smaller one. Rejected.
- **Delta debugging over subsets** (ddmin). The fault lists here have a
  handful of entries, so one-at-a-time removal to a fixpoint reaches the same
  1-minimal result in fewer runs. A larger list can bring ddmin later.
- **Reduce the Raft catalog's built-in faults.** They are code, not data. Making
  them data is a change to the Raft scenarios that Java's fixtures pin.
  Rejected.
- **Exit 1 when `explore` finds the target.** A benchmark expects to find
  failures; gating belongs to contracts (ADR-0048). Rejected.
- **Distribute runs on ComputeMesh now.** Each run is independent and named,
  so a space could be split later. Chronos opens no sockets. Deferred.

## Consequences

- A failure found by `explore` is a scenario file. `minimize` shrinks it,
  `contract` saves it, and `contract-check` and CodeProof gate on it.
- The suite's results change when the model changes. A change to a committed
  table is a visible, reviewable diff.
- The benchmark test makes `cargo test` slower by the suite's runs.

## Evidence

[EXP-0046](../06-experiments/EXP-0046-fault-benchmarks.md) records the suite's
results, and minimizations of its found failures.

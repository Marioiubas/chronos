---
title: "EXP-0049 — Cancellation and worker loss on real ComputeMesh 1.2.1, ten runs each"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0049 — Cancellation and worker loss on real ComputeMesh 1.2.1, ten runs each

This is milestone D3 of
[ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md). The
campaign covers the cancellation and worker-loss areas. Each of three
scenarios ran ten times against separate `cmesh` processes built from
ComputeMesh `v1.2.1`, with the harness of
[EXP-0048](EXP-0048-computemesh-differential-smoke.md):

- `cancel-running`: a cancel while four tasks run;
- `worker-kill`: `SIGKILL` of a worker, then its restart;
- `worker-stop` (new): `SIGSTOP` of a worker past the eviction, then
  `SIGCONT`.

The evidence has two sides, and they are kept apart:

- **The observations are implementation tests on one Linux container.** They
  are not production observations, and their counts are not performance
  figures.
- **The predictions are simulated results** (20 seeds each).

Ten runs is a small sample on one host, not a guarantee.

## Question and hypothesis

1. **Is D2's agreement stable over repeated runs?** This covers cancel finality
   (i7), a cancel's outcome, and a lost worker's reruns.
   *Counterexample:* any `discrepancy` across the 30 runs.
2. **Is the predicted orphan behaviour (H4) the rule or an accident?**
   *Counterexample:* a run with no orphan after `SIGKILL`.
3. **Does a frozen worker behave as the model's nearest fault predicts?** The
   model has no pause, so it models the freeze as a partition of the worker.
   *Counterexample:* another outcome, or other rerun counts.

## Method and controls

- **The new scenario.** `rust/differential/worker-stop.json` is committed at
  `f4793d9`. It uses 3 workers of 2 slots and 6 tasks of 80–120 ticks. The
  partition of `n3` runs from tick 30 to tick 130, which is 7.5 s to 32.5 s.
- **Why the mapping is approximate.** A frozen worker differs from a
  partitioned one in two ways:
  - it runs no timer until `SIGCONT`, so it cannot give up on the coordinator
    while frozen;
  - its task processes keep running, unaware of the freeze.

  The scenario file says this.
- **Harness.** ComputeMesh branch `claude/differential-harness` at
  `d32a620ee1c3b60c5e30c493e20c7d80e69624b3`, in the draft pull request
  Marioiubas/computemesh#16. It adds `Fault::StopWorker` and
  `Fault::ContinueWorker`, which send `SIGSTOP` and `SIGCONT` to the worker's
  pid. `src/` is unchanged, so the system revision recorded is `4108eea…`.
  `cargo fmt` and `clippy -D warnings` are clean.
- **Command.**

  ```sh
  CHRONOS_RUNS=10 cargo test --release --test differential -- --ignored --test-threads 1 \
      cancel_running worker_kill worker_stop
  ```

  It took 16 min 42 s. One smoke run of `worker_stop` came first, with
  uncommitted changes. It is not part of this record.
- **Chronos.** The binary is built from `f4793d9` with a clean tree. For each
  scenario it ran `predict` with 20 seeds and then `compare`. `verify-evidence`
  verified all 6 bundles.

## Reproducibility record

- **Sources.**
  - Chronos: branch `claude/blissful-gates-63nq3i`, scenario and binary at
    `f4793d9`.
  - Harness: `d32a620`.
- **Toolchain and host.** Rust 1.97.0 on Linux 6.18.44 x86_64, executed
  2026-12-20. Every process ran as one OS user.
- **Data.** [`data/exp-0049/`](data/exp-0049/) holds, for each scenario:
  - the prediction;
  - the observation, with 10 runs;
  - the differential report (JSON and CSV);
  - both manifests.

  Wall-clock details of every run are under each observation's `volatile`
  part, which Chronos does not compare.
- **Not bit-reproducible.** A real run has no seed that replays it.

## Observations

**Verdicts** (`compare`, over 10 runs each):

| Scenario | Outcomes | agree | reproduced | discrepancy | not_observable | not_exercised |
|---|---|---|---|---|---|---|
| cancel-running | `1:CCCCCC` ×10 | 100 | 0 | 0 | 90 | 30 |
| worker-kill | `1:SSSSSSSSSSSS` ×10 | 110 | 10 (h4 ×10) | 0 | 80 | 20 |
| worker-stop | `1:SSSSSS` ×10 | 110 | 0 | 0 | 80 | 30 |

**Counts across the ten runs**, with the predicted range in brackets:

| Scenario | runs_started | reruns | overlapping_tasks | orphaned_runs |
|---|---|---|---|---|
| cancel-running | 4 ×10 [4] | 0 ×10 [0] | 0 ×10 [0] | 0 ×10 [0] |
| worker-kill | 14 ×10 [13–14] | 2 ×10 [1–2] | 2 ×9, 1 ×1 [0–2] | 2 ×10 [1–2] |
| worker-stop | 8 ×10 [8] | 2 ×10 [2] | 2 ×7, 1 ×3 [0–2] | 0 ×10 [0] |

The properties the harness sees passed in every run where they were exercised.
Those are i3 (a proxy), i4 and i6 (partial), i7 and h2. The exception is h4,
which failed in every worker-kill run, as predicted.

**Facts seen, not judged.**

- **A frozen worker gives up on resume.** On `SIGCONT` it logged at once
  `coordinator silent for 20s, reconnecting` and rejoined within about 0.5 s.
- **A frozen worker's tasks finish unaware.** They ran to their natural end
  while the worker was frozen. Their results were never reported, because the
  coordinator had already evicted the worker, at about 22.5 s in the smoke
  run's log, and requeued its two tasks.
- **These are differences from the partition the model uses,** where the
  worker's own 20 s timer fires during the fault and kills its tasks. They
  change overlap lengths, which Chronos does not compare. They change no count
  in these runs.
- **Overlap depends on task length.** In the worker-stop runs, the 20 reruns
  were set against their frozen originals, using the samples in `volatile`.
  - **17 overlapped**, by about 0.5 s to 6.8 s.
  - **3 did not:** the original had finished about 3.3 s before its rerun
    started.
  - Those 3 are exactly the 3 runs with `overlapping_tasks` 1. So the count
    reflects which task lengths the frozen worker held, not the 100 ms
    sampling.

## Analysis and limitations

- **Question 1: supported.** All 30 runs gave no discrepancy. D2's cancel and
  worker-kill results were not one-offs.
- **Question 2: supported.** Every `SIGKILL` left 2 task processes alive, 10
  times out of 10, as the model predicts. ComputeMesh documents this on Unix.
  It is `reproduced`, not a defect, and whether to change it is the owner's
  decision (ADR-0052 §7).
- **Question 3: supported for counts and outcomes.** The partition the model
  uses is a sufficient stand-in at this level, but not in its timing (see
  above). A pause fault in the model would be a new model version and ADR.
  Nothing here requires one.
- **Not observable** from outside:
  - i1, i2, i5, i8, i9, i10 and i11;
  - h1, and `results_lost_to_restarts`.
- **Limits.**
  - One host, one OS user, loopback TCP.
  - Task lengths are spread by index, not drawn as the model draws them.
  - The same three workers start in the same order in every run.
  - Ten runs per scenario.
- **Still open from D2.** stale-partition's placement discrepancy
  (EXP-0048) belongs to the stale-lease area. It is tested in D4 and triaged in
  D5.

## Run history

- **2026-12-20, smoke run.** One `worker_stop` run with uncommitted harness
  changes: outcome `1:SSSSSS`, reruns 2, 1 overlapping task. Its logs, kept in a
  scratch directory, gave the eviction and resume times quoted above. It is not
  committed.
- **2026-12-20, this record.** Harness `d32a620`, Chronos `f4793d9`, ten runs
  of each scenario in one command. Results as tabled.

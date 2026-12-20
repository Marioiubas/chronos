---
title: "EXP-0050 — Stale leases and publication across a restart on real ComputeMesh 1.2.1, ten runs each, with a control"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0050 — Stale leases and publication across a restart on real ComputeMesh 1.2.1, ten runs each, with a control

This is milestone D4 of
[ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md). The
campaign covers the stale-lease and artifact-publication areas, with ten runs
each of two scenarios against separate `cmesh` processes built from `v1.2.1`:

- `stale-partition`: a relay goes silent in front of worker `n2` past the
  eviction, then heals.
- `publish-restart`: the `--durable-fsync` coordinator is killed with
  `SIGKILL`, then restarted on its state.

The campaign found count discrepancies in stale-partition again. A control of
ten more runs, after one harness change, tested the explanation.

The evidence has two sides, and they are kept apart:

- **The observations are implementation tests on one Linux container.** They
  are not production observations, and their counts are not performance
  figures.
- **The predictions are simulated results** (20 seeds each).

## Question and hypothesis

1. **Do stale leases and publication across a restart stay inside the
   prediction over ten runs?** The properties at stake are fencing (i3, a
   proxy), published outputs matching their records (h2), and acknowledged
   work surviving a restart (h3). *Counterexample:* any `discrepancy`.
2. **Does D2's stale-partition count discrepancy recur, and why?**
   ([EXP-0048](EXP-0048-computemesh-differential-smoke.md)) *Hypothesis,
   formed after the campaign:* both schedulers send a task to the worker with
   the most free slots and break ties by the lowest worker id. Ids follow the
   order in which workers join. The model's workers join as n2, n3, n4, and
   the harness started all three at once, so `n2`, the only worker behind the
   relay, usually joined later.
   *Counterexample:* discrepancies that remain once workers join in the
   model's order.

## Method and controls

- **Campaign.** Harness `d32a620`, unchanged since D3; `src/` is still
  `v1.2.1`. The command was:

  ```sh
  CHRONOS_RUNS=10 cargo test --release --test differential -- --ignored --test-threads 1 \
      stale_partition publish_restart
  ```

  It took 14 min 41 s.
- **Reading the code.** After the campaign I read how each side places a task.
  - ComputeMesh `src/scheduler.rs`: `Scheduler::schedule` documents and
    implements "least loaded eligible worker … ties broken by lowest id".
  - Chronos `rust/src/computemesh/scheduler.rs`: `schedule` does the same.

  So with 4 tasks on 3 workers of 2 slots, the first worker to join gets 2
  tasks and the others 1.
- **Harness change.** Commit `3114ac3` on the draft pull request
  Marioiubas/computemesh#16. Workers now start one at a time, and each must
  join before the next starts. The harness checks that the coordinator's ids
  follow the scenario's order and records `join_order` in `volatile`. No other
  change was made, and no prediction was touched.
- **Control.** Ten more `stale_partition` runs at `3114ac3`, which took
  552 s.
- **Chronos.** The binary is built from `fa22105` with a clean tree. For each
  scenario it ran `predict` with 20 seeds and then `compare`. `verify-evidence`
  verified all 6 bundles.

## Reproducibility record

- **Sources.**
  - Chronos: branch `claude/blissful-gates-63nq3i` at `fa22105` for the
    binary.
  - Harness: `d32a620` for the campaign and `3114ac3` for the control.
- **Toolchain and host.** Rust 1.97.0 on Linux 6.18.44 x86_64, executed
  2026-12-20. Every process ran as one OS user.
- **Data.** [`data/exp-0050/campaign/`](data/exp-0050/campaign/) holds both
  scenarios, and [`data/exp-0050/control/`](data/exp-0050/control/) holds the
  control. Each has the prediction, the observation with 10 runs, the
  differential report (JSON and CSV), and both manifests.
- **Not bit-reproducible.** A real run has no seed that replays it.

## Observations

**Verdicts** (`compare`, over 10 runs each):

| Run set | Outcomes | agree | reproduced | discrepancy | not_observable | not_exercised |
|---|---|---|---|---|---|---|
| campaign: publish-restart | `1:SSSSSS` ×10 | 120 | 0 | 0 | 80 | 20 |
| campaign: stale-partition | `1:SSSS` ×10 | 89 | 0 | **21** | 80 | 30 |
| control: stale-partition (ordered joins) | `1:SSSS` ×10 | 110 | 0 | **0** | 80 | 30 |

**stale-partition counts**, with the predicted range in brackets:

| Run set | runs_started [6] | reruns [2] | overlapping_tasks [2] |
|---|---|---|---|
| campaign, workers started at once | 5 ×7, 6 ×3 | 1 ×7, 2 ×3 | 1 ×7, 2 ×3 |
| control, ordered joins (`n2, n3, n4` in all 10) | 6 ×10 | 2 ×10 | 2 ×10 |

**What the 21 discrepancies are.** They are 7 runs with 3 counts each. In every
campaign run, reruns and overlapping tasks both equal the number of tasks the
cut-off worker held: 1 in 7 runs, 2 in 3.

**publish-restart counts.**

- runs_started was 9 ×10 [7–12], reruns 3 ×10 [1–6], restarts 1 ×10 [1].
- h2 and h3 passed 10 of 10. The job was whole after every restart, and the
  epoch went from 1 to 2.

**Facts seen, not judged.**

- **A coordinator kill ends running tasks on every worker.** The three tasks
  running at the kill (tick 45) were seen alive until within a few ms of it,
  then gone, in all 10 runs. Each worker killed its tasks when it lost its
  connection. They reran after the restart under the same `CMESH_ATTEMPT`
  number, 1, as in D2.
- **Cut-off tasks ended at the worker's idle limit.** In stale-partition, the
  cut-off worker's tasks ended when its 20 s limit fired, at about 27 s, while
  their reruns had started at about 18.7 s, as in D2.

## Analysis and limitations

- **Question 1: supported.**
  - publish-restart agreed in 10 of 10 runs.
  - stale-partition agreed on every property in all 20 runs, and on every
    count in the control.
  - i3 (proxy), i4, i6 and h2 passed in all 30 runs where they were exercised.
- **Question 2: the discrepancy recurred, and the control supports the
  explanation.**
  - With workers joining in the model's order, 10 of 10 runs agreed on every
    count. Before, 7 of 10 had not.
  - Neither ComputeMesh nor the model was wrong about placement. Both follow
    the same documented rule.
  - The harness had not reproduced an initial condition the scenario fixes.
    That is ADR-0052 §7's kind 2, a harness error, and not kind 3 as EXP-0048's
    preliminary reading said. The control is the evidence. D5 records the
    triage.
- **How the control was used.** The prediction was not widened, and the
  campaign's discrepancies stay in its data as observed. The control is a
  separate run set at a separate harness revision.
- **What changed for D2 and D3.** Their harness revisions started workers at
  once, so their join order was a race. Their verdicts stand as recorded for
  those revisions:
  - in D3, 30 runs gave no discrepancy;
  - in D2, stale-partition's discrepancy is explained here.
- **Not observable** from outside:
  - i1, i2, i5, i8, i9, i10 and i11;
  - h1, and `results_lost_to_restarts`.
- **Limits.**
  - One host, one OS user, loopback TCP, and a relay in user space.
  - Ten runs per set.
  - Task lengths are spread by index.

## Run history

- **2026-12-20, campaign.** Harness `d32a620`, both scenarios ten times in one
  command. stale-partition had 21 discrepancies.
- **2026-12-20, reading and change.** Both schedulers were read, and harness
  `3114ac3` made workers join in order.
- **2026-12-20, control.** Ten `stale_partition` runs at `3114ac3`, with no
  discrepancy.

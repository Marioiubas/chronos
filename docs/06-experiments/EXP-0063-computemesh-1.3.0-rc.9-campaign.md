---
title: "EXP-0063 — The rc.9 campaign on Linux and macOS: 19 scenarios, ten real runs each"
type: experiment
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# EXP-0063 — The rc.9 campaign on Linux and macOS: 19 scenarios, ten real runs each

## Question

Do real runs of ComputeMesh 1.3.0-rc.9 match the predictions of
[ADR-0062](../05-decisions/0062-computemesh-1.3.0-rc.9-model.md)? In particular, does
`restarts` stay inside the bound rc.9 documents when a service is stopped while a
replica waits to start again?

A counterexample is any `discrepancy` verdict, or a run that fails `s3c-restart-bound`.

## Kinds of result

- **Simulated:** the predictions (20 seeds per scenario).
- **Implementation tests:** the 380 observed runs, 190 on GitHub-hosted Linux machines
  and 190 on the owner's Mac.
- **Not here:** production observations, performance results, or an acceptance verdict.

## Setup

| Item | Value |
|---|---|
| System (Linux) | ComputeMesh `e4a7c96a4b9391d2a5e4ded294b9ef702e910cd9`, the frozen rc.9 package; Linux x86_64 archive sha256 `42cb7a1a…2707ff0`, binary `6de15b44…21dbaff` |
| System (macOS) | the same package; arm64 archive sha256 `6a15ca34…0670467f`, binary `ff9dcf6c678c…` |
| Package check | `SHA256SUMS` and every `.buildinfo` equal those committed on ComputeMesh `evidence/release-candidates` at `18a1cd7` |
| Harness | `tests/differential-rc9` at `9608d3c`, draft pull request Marioiubas/computemesh#32; `src/` unchanged |
| CI run | workflow run 50967753117, attempt 1, ubuntu-22.04, one job per scenario, 19 of 19 jobs green, about 126 job minutes |
| macOS run | macOS 26.5.2, Apple M4, 10 cores; the same harness commit; three lanes at once, beside another project's fuzzing job (load average 9 to 38) |
| Chronos | Linux verdicts: `f49c0d6`, Rust 1.97.0. macOS verdicts: `308c468`, Rust 1.100.1. Both clean trees, with the same `sources=` hash |
| Predictions fixed first | yes: the model and the scenarios were committed before the campaign, and `compare` refuses an observation of a scenario file with another hash. One run per scenario had been made locally as a check of the harness; nothing in the model was changed after it |

From the repository root, for each scenario `S`, with `D` =
`docs/06-experiments/data/exp-0063`:

```sh
chronos predict rust/differential/rc9/S.json $D/predictions runs=20
chronos compare $D/predictions/S-prediction.json $D/observations/S/run-*.json $D/differentials
```

The recorded files list the runs in the order 1 to 10; `run-*` puts 10 second.

For macOS the observations and the outputs are under `$D/macos/`, compared with the same
predictions. The Mac also predicted all 19 files itself, byte for byte the same.

## Results

**macOS gave the same result as Linux.** For every scenario the outcome, every
measurement and every property status are the same in all twenty runs. So the numbers
below hold for each host.

**On each host 190 of 190 runs completed; none was inconclusive.** Each host has 4,470
verdicts:

| Verdict | Count | Meaning |
|---|---|---|
| agree | 1,810 | observed as predicted |
| reproduced | 30 | a predicted failure, `h4-no-orphans`, was observed |
| discrepancy | 20 | all in `cancel-then-worker-kill`, below |
| not_exercised | 370 | the scenario does not reach the property |
| not_observable | 2,240 | it cannot be seen from outside the binary |

**The gap rc.9 documents.** Every run of a scenario gave the same numbers:

| Scenario | starts | `restarts` | Documented bound | `s3c` |
|---|---|---|---|---|
| `service-stop-during-backoff` | 3 | 3 | 2..3 | pass, 10 of 10 per host |
| `service-two-replicas-backoff` | 6 | 6 | 4..6 | pass, 10 of 10 per host |
| `service-stop-while-running` (control) | 3 | 2 | 2..2 | pass, 10 of 10 per host |

**The other service scenarios.** `s3c` passed in all 90 runs on each host:

| Scenario | starts | `restarts` | k |
|---|---|---|---|
| `service-replica-exit` (2 replicas) | 4 | 2 | 0 |
| `service-commit-fails` (2 replicas) | 4 | 2 | 0 |
| `service-worker-kill` | 2 | 1 | 0 |
| `service-worker-kill-before-start` | 1 | 1 | 1 |
| `service-worker-kill-while-committing` (CM13-05) | 1 | 0 | 0 |
| `service-coordinator-kill-after-commit` | 2 | 1 | 0 |
| `service-coordinator-kill-before-commit` | 1 | 0 | 0 |
| `service-coordinator-kill-before-start` | 1 | 1 | 1 |
| `service-start-fails` (CM13-06; 4 tries failed first) | 1 | 0 | 0 |

`i7-no-requeue-after-cancel` passed in all 50 runs per host that cancel a job or stop
a service.

**Timing.** The latest fault came 638 ms after its planned time on Linux and 558 ms on
macOS. The harness calls a run inconclusive above 1,000 ms. Most of the late ones are
`service-start-fails` making its folder writable again, on both hosts.

## Triage (ADR-0052 §7)

- **`cancel-then-worker-kill`: kind 2, a harness error.** Each run has two
  discrepancies: `h4-no-orphans` passed where a failure is predicted, and
  `orphaned_runs` was 0, not 2.
  - The scenario wants the worker killed while an Abort is still on its way.
  - In all ten runs on each host four task processes were alive at the cancel and none at
    the kill, one tick (250 ms) after the cancel's planned time. The aborts had already ended the tasks, so there was nothing
    to orphan.
  - The harness still cannot place that kill. This is the cause ADR-0054 §6a gives for
    rc.4, checked again here. The prediction was not changed, and these runs say
    nothing about the aimed window.
- **`h4-no-orphans`: reproduced, not new.** After a worker's SIGKILL its tasks keep
  running, in `worker-kill`, `worker-loss-bound` and `service-worker-kill`.
  ComputeMesh documents this.
- **No real defect (kind 4)**, so no regression contract is drafted.

## What this supports, and what it does not

- On these scenarios rc.9 on Linux x86_64 and macOS arm64 counts restarts as it documents, including the one
  ahead per waiting replica. CM13-04, CM13-05 and CM13-06 did not come back.
- Ten identical runs on each of two hosts are evidence, not proof. The runs repeat
  one schedule each; they do not search for others.
- Half of the verdicts are `not_observable`. The coordinator's internal invariants were
  not tested here.
- One documented state was never placed: a replica waiting because no worker is free.
- k was at most 1, so the sum of several k allowances was not exercised.
- The model and the harness were written by the same AI assistant. An independent
  review of both is still needed.
- **Windows was not run.** Its open process-cleanup concern (EXP-0061, on the other
  branch) is untouched by this result.
- The macOS runs shared the machine with other work, so nothing here is a speed.

## Data

In [`data/exp-0063/`](data/exp-0063/compare.out): `compare.out` (every command's output),
`predictions/`, `observations/` (190 files), `differentials/`, and `artifacts.tsv` (the
CI artifacts' ids and digests). `macos/` holds the same for macOS.

The full bundles hold logs that print tokens, so they are not committed. They are CI
artifacts kept until 2027-03-22. All 19 archives matched their digest, and all 19
`SHA256SUMS` verified. The macOS bundles are on the owner's Mac only.

## Run history

- 2026-12-22: CI run 50967536857 at harness `c936aa1`, discarded. The workflow's own
  clean-up killed the process writing its log, so each job that finished exited 137.
  The run was cancelled and its data was not compared.
- 2026-12-22: CI run 50967753117 at `9608d3c`, recorded above.
- 2026-12-22: macOS, stopped by this session after about a minute and discarded: the
  background limit was too short for the lanes. One run had finished; it is not counted.
- 2026-12-22: macOS, 190 runs into fresh folders, recorded above.

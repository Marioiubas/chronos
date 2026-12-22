---
title: "EXP-0067 — Predictions for the service checks s1 to s6 on ComputeMesh 1.3.0-rc.9 (ADR-0064 C2)"
type: experiment
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# EXP-0067 — Predictions for the service checks s1 to s6 on ComputeMesh 1.3.0-rc.9 (ADR-0064 C2)

## Question

What does `computemesh-1.3.0-rc.9+m2` predict for services that crash, turn unhealthy or are
stopped, and do its predictions agree with the names it is built from?

These predictions are committed before any real run of s1 to s6. A counterexample here is a
failed service check, or a difference from rc.9's recorded predictions
([EXP-0063](EXP-0063-computemesh-1.3.0-rc.9-campaign.md)) in something both names report.

## Kinds of result

**Simulated only.** No ComputeMesh process was run. Nothing here is evidence that ComputeMesh
keeps s1 to s6.

## Method

| Item | Value |
|---|---|
| Model | `computemesh-1.3.0-rc.9+m2` ([ADR-0064](../05-decisions/0064-computemesh-rc9-service-checks.md)), read from ComputeMesh `e4a7c96` (1.3.0-rc.9) |
| Chronos | `4ec275a`, clean tree, Rust 1.97.0, release, Linux x86_64 |
| Scenarios | 10 in `rust/differential/rc9-m2/`; rc.9's 12 service files, unedited, read with `model=` |
| Seeds | 1 to 20 for each file. Jitter and loss are 0, so only the failing commits vary with the seed |
| Data | `docs/06-experiments/data/exp-0067/predictions/`: a prediction and an evidence file for each scenario |

From the repository root, for each scenario file:

```sh
chronos predict FILE docs/06-experiments/data/exp-0067/predictions runs=20 model=computemesh-1.3.0-rc.9+m2
```

`rust/tests/rc9_m2_predictions.rs` makes all 22 again and compares them byte for byte with the
committed ones.

## Observations

**The ten scenarios of `rc9-m2/`.** No service check fails. "Not reached" means that no seed
exercised the check.

| Scenario | Outcome | Starts | `restarts` | Unhealthy kills | Not reached |
|---|---|---|---|---|---|
| `replica-crash` | both run | 3 | 1 | 0 | s6 |
| `replica-crash-loop` | waiting to start | 9 | 9 | 0 | s6 |
| `replica-worker-kill` | both run | 3 | 1 | 0 | s2, s6 |
| `replica-coordinator-restart` | both run | 4 | 2 | 0 | s2, s6 |
| `replica-unhealthy` | runs | 4 | 3 | 3 | s6 |
| `replica-stale-report` | both run | 11 | 9 | 9 | s6 |
| `service-stop` | both stopped | 2 | 0 | 0 | s2 |
| `service-stop-while-held` (new) | stopped | 0 | 0 | 0 | s1, s2, s4, s5 |
| `replica-unhealthy-commit-fails` (new) | runs, 17 of 20 | 0 to 4 | 0 to 3 | 0 to 3 | s6 |
| `replica-unhealthy-coordinator-restart` (new) | runs | 2 | 1 | 1 | s2, s6 |

- In `service-stop-while-held` nothing ever runs. With the model's earlier rule, which
  started a service stopped in that moment, s6 fails in all 20 seeds.
- In `replica-unhealthy-commit-fails`, three seeds never save the service itself, so nothing
  is exercised in them. In seven, a start whose record failed is tried again after an unhealthy
  kill, which is what the scenario is for.

**rc.9's twelve files.** All twelve give the outcomes, checks and measurements of rc.9's
recorded predictions in everything both report. The new checks s1 to s6 hold wherever they
are exercised. s6 is exercised in the three files that stop a service.

**One predicted failure, and it is not new.** `h4-no-orphans` fails in `replica-worker-kill`
and `service-worker-kill`: a killed worker leaves its process running. It is a hypothesis, not
a service check. rc.9's own name predicts it, and EXP-0063 observed it.

**Against rc.3 (`+m2`), on the seven copied files.** Outcomes and s1 to s6 are the same.
`s8-restarts-counted` failed under rc.3 in three of them, because rc.3 left lost workers and
coordinator restarts out of `restarts`. rc.9 counts them, and `s3c` holds in all seven.
In `replica-worker-kill` the overlap is one tick shorter, because rc.9 saves a start before
sending it.

## Analysis and limitations

**One scenario sits on a one-tick race.** Each fault and stop in the ten files was moved by one
and two ticks, one at a time (20 seeds each; a scratch script, not committed). No outcome,
check, or count of starts, restarts, kills and losses changed, except in `replica-coordinator-restart`: with the crash one tick later, or the recovery one
tick earlier, `restarts` is 4 instead of 2, and two dispatches never start. The workers then
try to reconnect in the very tick in which the coordinator returns. Every service check holds
either way. The model cannot order events less than a tick (250 ms) apart, so a real run may
show 2 or 4. The file was not changed, because ADR-0064 asks for an exact copy. If real runs
reach the other order, the prediction may be widened only by a sweep file with its own
decision (ADR-0055), written before those runs.

- **What cannot be run as it is.** `replica-unhealthy-commit-fails` needs a disk that fails a
  quarter of all commits, and `service-stop-while-held` one that takes 2 s. The real runs (C3)
  need a way to cause both, or these two stay predictions.
- **What the real harness does not report.** rc.9's harness does not report s1 to s6. C3 needs a harness
  that does.
- **The default backoff limit.** Six of the seven copies give no `max_backoff`, so they now get
  rc.9's 300 s instead of 60 s. That changes
  nothing in them: even a limit of 8 s gives the same predictions.
- Twenty seeds that draw nothing are one run repeated. Except where commits fail, a prediction
  here rests on a single schedule.
- C1-1, the possible defect ADR-0064 describes, is not among these scenarios. It needs a stop
  whose commit fails, and s1 would then fail.

## Run history

- 2026-12-22, `4ec275a`: 22 predictions made, reproduced byte for byte by the test.

## AI assistance

Written by Claude Code. The student should be able to explain why predictions are committed
before the runs they predict, and why one tick decides the restart count in one of them.

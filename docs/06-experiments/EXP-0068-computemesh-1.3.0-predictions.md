---
title: "EXP-0068 — Predictions for services on ComputeMesh 1.3.0, before its real runs (ADR-0065 C3a)"
type: experiment
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# EXP-0068 — Predictions for services on ComputeMesh 1.3.0, before its real runs (ADR-0065 C3a)

## Question

What does `computemesh-1.3.0` predict for the 23 service scenarios that ADR-0065 will run on the
released ComputeMesh 1.3.0?

They are committed before any of those runs. A real run that disagrees is a discrepancy to
explain, not a reason to edit a prediction.

## Kinds of result

**Simulated only.** No ComputeMesh process was run. Nothing here is evidence about ComputeMesh
itself.

## Method

| Item | Value |
|---|---|
| Model | `computemesh-1.3.0` ([ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md)): rc.9+m2's rules, read from ComputeMesh `95f7339` (`v1.3.0`) |
| Chronos | `4dc345e`, clean tree, Rust 1.97.0, release, Linux x86_64 |
| Scenarios | 23 in `rust/differential/1.3.0/`: 7 copied from rc.3, 12 from rc.9, 4 new |
| Seeds | 1 to 20 for each file. Only `service-commit-fails` draws anything |
| Data | `docs/06-experiments/data/exp-0068/predictions/`: a prediction and an evidence file for each scenario |

From the repository root, for each scenario file:

```sh
chronos predict FILE docs/06-experiments/data/exp-0068/predictions runs=20
```

`rust/tests/v1_3_0_predictions.rs` makes all 23 again and compares them byte for byte.

## Observations

**The nineteen copies** predict exactly what
[EXP-0067](EXP-0067-computemesh-rc9-m2-predictions.md) predicted for them, apart from the names
of the model, the revision and the file. A test checks this.

**The four new scenarios** give the same result for every seed:

| Scenario | Outcome | Starts | `restarts` | Checks that fail | Not reached |
|---|---|---|---|---|---|
| `service-stop-while-held` | stopped | 0 | 0 | none | s1, s2, s4, s5 |
| `replica-unhealthy-commit-held` | runs | 2 | 1 | none | s6 |
| `replica-unhealthy-coordinator-restart` | runs | 2 | 1 | none | s2, s6 |
| `service-stop-not-saved` | stopped | 1 | 0 | **s1** | s2 |

**`service-stop-not-saved` shows finding C1-1 step by step:**

1. The disk is held at tick 50. The service is stopped at 60, and its replica ends at 61.
2. The stop's commit waits twice for 5 s and fails at 101. The client is told that the stop
   failed.
3. The replica's end is saved as cancelled at 106, when the disk is free again.
4. The coordinator restarts at 150. It finds a service that is not cancelled, with a replica
   that is. Nothing starts that replica again, so s1 fails.

`chronos minimize` keeps the hold, its release, the stop and the restart. The failure needs all
four.

**Moving the times.** Each fault and stop of the four new files was moved by one and by two
ticks, one at a time (5 seeds each; a scratch script, not committed). All 86 moved schedules
gave the same prediction. As a control, larger changes did change it, with the exception below.

## Analysis and limitations

- **One prediction does not show that its own fault happened.** If the disk is released before
  the commit fails, `replica-unhealthy-commit-held` still predicts 2 starts and 1 restart. That is the
  rule being tested: a start that failed to commit counts nothing. So a real run counts only if
  ComputeMesh's log shows the failed commit. Otherwise it is inconclusive (ADR-0065 §5).
- `service-commit-fails` allows 0 to 4 starts and 0 to 2 restarts, because its commits fail at
  random. It is a weak test, kept because it is a copy.
- **The held disk is a model of a lock.** SQLite looks at a held lock at most every 100 ms, and
  the model once per tick (250 ms). A release within that distance of a timeout could go
  either way in a real run. No scenario comes that close.
- The model refuses a coordinator that starts, or loses power, while the disk is held. What
  ComputeMesh does then is not modeled.
- Twenty seeds that draw nothing are one run repeated.
- `h4-no-orphans`, a hypothesis, is predicted to fail in `replica-worker-kill` and
  `service-worker-kill`, as before.

## Run history

- 2026-12-22, `4dc345e`: 23 predictions made, reproduced byte for byte by the test.

## AI assistance

Written by Claude Code. The student should be able to explain why a prediction that fails a
check can still be the right prediction, and why a run must prove that its fault happened.

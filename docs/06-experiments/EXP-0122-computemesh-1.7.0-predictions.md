---
title: "EXP-0122 — Predictions for ComputeMesh 1.7.0, before its real runs"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-02
tags: [chronos]
---

# EXP-0122 — Predictions for ComputeMesh 1.7.0, before its real runs

## Question

What does the model `computemesh-1.7.0` ([ADR-0078](../05-decisions/0078-computemesh-1.7.0-restart-repair.md)) predict for the 31 service scenarios that will run on the released ComputeMesh 1.7.0? Nine of
them are about finding C1-1: a stop that cannot be saved, and then a coordinator restart.

They are committed before any of those runs. A real run that disagrees is a discrepancy to explain, not a reason to edit a prediction.

## Kinds of result

**Simulated only.** No ComputeMesh process was run. Nothing here is evidence about ComputeMesh itself.

## Method

| Item | Value |
|---|---|
| Model | `computemesh-1.7.0`: the rules of `computemesh-1.3.0+m3` and seven more, read from ComputeMesh `88b176e` (`v1.7.0`) |
| Chronos | `157b47b`, clean tree, Rust 1.97.0, release, Linux x86_64 |
| Scenarios | 31 in `rust/differential/1.7.0/`: 23 copied from 1.3.0, eight new |
| Seeds | 1 to 20 for each file. Only `service-commit-fails` draws anything |
| Data | `docs/06-experiments/data/exp-0122/predictions/`: a prediction and an evidence file for each scenario |

From the repository root, for each scenario file:

```sh
chronos predict FILE docs/06-experiments/data/exp-0122/predictions runs=20
```

`rust/tests/v1_7_0_predictions.rs` makes all 31 again and compares them byte for byte.

## Observations

**22 of the 23 copies** predict exactly what [EXP-0068](EXP-0068-computemesh-1.3.0-predictions.md) predicted for 1.3.0. A test checks this. The one that differs is `service-stop-not-saved`, which is C1-1.

**The nine scenarios about the lost stop.** The last column is what the model of 1.3.0 says about the same schedule.

| `service-stop-not-saved…` | Starts | Restarts counted | At the end | 1.3.0 |
|---|---|---|---|---|
| (the original) | 2 | 1 | runs | **s1 fails** |
| `-two-replicas` | 4 | 2 | both run | **s1 fails** |
| `-again-after-restart` | 2 | 1 | stopped | **s1 fails** |
| `-second-restart` | 3 | 2 | runs | **s1 fails** |
| `-short-hold` | 2 | 1 | runs | passes: its second try saves the stop |
| `-killed-while-held` | 2 | 1 | runs | passes |
| `-again-in-time` | 1 | 0 | stopped | passes |
| `-during-backoff` | 4 | 3 | runs | passes |
| `-before-its-start` | 1 | 0 | runs | passes |

**Why five pass on 1.3.0** (added on 2027-01-01, after the runs had begun; no prediction changes):

- In `-short-hold`, `-during-backoff` and `-before-its-start` 1.3.0 waits twice for the disk, and by the clock of these schedules the second try saves the stop. So in the model the stop is not lost there.
- In `-killed-while-held` nothing is saved, so nothing is left that could stay stopped. In `-again-in-time` the second stop is saved before the restart.

**On the real 1.3.0 the stop is lost in all three** (corrected on 2027-01-02, after the review). The real harness releases the disk in `-before-its-start` only after the client has been told that the stop failed. On 1.3.0 that is later than this schedule says, the stop is lost, and s1 fails. The model of 1.3.0
says the same when it gets those times. In `-short-hold` the service stays down as well, and in `-during-backoff` it comes back. [EXP-0123](EXP-0123-computemesh-1.7.0-campaign.md) has the runs.

On 1.7.0 no invariant fails in any of the 31. `h4-no-orphans`, a hypothesis, is predicted to fail in `replica-worker-kill` and `service-worker-kill`, as before.

**What the model does in the original scenario:**

1. The disk is held at tick 50. The service is stopped at 60, and its replica ends at 61.
2. After one wait of 5 s the stop fails at 81. The client is told.
3. The end of the replica is tried from 82 to 102, kept, and saved at 106 by the next try. The disk is free by then.
4. The coordinator restarts at 150. It finds a replica stored as cancelled in a service that is not stopped. It starts the replica again.

**Moving the times.** In the nine files each fault and stop was moved by one and by two ticks, one at a time (a scratch script, not committed). Of 224 moved schedules 24 predict something else:

- **16 are one race.** The coordinator comes back in the very tick in which the worker tries to reconnect, and the loss is counted twice. With the crash at 140 that happens only if the coordinator is away for 5, 11, 21 or
  39 ticks. Here it is away for 10. Real workers try 0.5, 1.5, 3.5 and 7.5 s after the crash and the coordinator returns after 2.5 s, so a real run stays a second away from it.
- **Six are in `-during-backoff`.** Two of them are that race as well. In the other four the hold comes before the third exit is saved, or the stop and the hold change places. The harness has to check that the exit was saved.
- **Two leave the time range** and are refused.

**Random schedules** (a scratch script, not committed): 3,000 with stops, holds, exits and restarts fail no invariant. The same search on the model of 1.3.0 finds C1-1 in 12 of 1,500.

## Analysis and limitations

- **The model follows the source, and so do its checks.** It cannot find a fault in code that it leaves out. ADR-0078 lists what that is.
- **Five of the nine scenarios pass on 1.3.0 too.** They ask whether the repair broke something, not whether it repairs C1-1. For that, four scenarios count.
- **With a power cut** on top, the random search makes `s3c-restart-bound` fail on both models: the disk forgets a start, so nobody counts it. [ADR-0064](../05-decisions/0064-computemesh-rc9-service-checks.md)
  names that, and no scenario here cuts the power.
- **The copied files keep their old descriptions.** `service-stop-not-saved` still says that s1 is predicted to fail. That was true of 1.3.0.
- **The held disk is a model of a lock.** SQLite looks at a held lock at most every 100 ms, and the model once per tick (250 ms).
- Twenty seeds that draw nothing are one run repeated.

## Run history

- 2027-01-01, `157b47b`: 31 predictions made, reproduced byte for byte by the test.

## AI assistance

Written by Claude Code. The student should be able to explain why a scenario that passes on both versions is still worth running, and why it is no evidence for the repair.

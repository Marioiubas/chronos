---
title: "EXP-0064 — Do the two ComputeMesh services models agree?"
type: experiment
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# EXP-0064 — Do the two ComputeMesh services models agree?

## Question

Two sessions built a model of ComputeMesh services from the same base,
`f50c973`: this branch for rc.3, the other line for rc.4 to rc.9
([EXP-0062](EXP-0062-computemesh-rc4-rc7-independent-check.md)). Where both can
express a run, do they predict the same thing? If so, one model with a few
version rules can replace both ([ADR-0063](../05-decisions/0063-one-computemesh-services-model.md)).

A counterexample is a shared outcome, measurement or check that differs and that
a recorded code change between rc.3 and rc.4 does not explain.

## Method

- **Builds.** This branch at `ea814a0`; the other line at `f49c0d6` (branch
  `claude/computemesh-1.3.0-rc.9-campaign`). Both release builds, in the Linux
  container, 2026-12-22. No ComputeMesh process was run.
- **Batch.** `scenario` on this branch's eight rc.3 batch files, both builds; the
  traces and invariant reports compared with `cmp`.
- **Services.** All 19 service scenarios (7 here, 12 in the other line's `rc9/`)
  were translated for both builds: `computemesh-1.3.0-rc.3+m2` here,
  `computemesh-1.3.0-rc.4` there. Only the model name, the run's name and the
  spelling of a replica's exit change. Then `predict … runs=20` on each.
- **Evidence files.** `compare` by both builds on EXP-0063's rc.9 predictions and
  observations, Linux and macOS, against the recorded differentials.
- **Data.** [`services-compared.tsv`](data/exp-0064/services-compared.tsv),
  [`batch-rc3-outputs.tsv`](data/exp-0064/batch-rc3-outputs.tsv), and the 14
  translated pairs in `data/exp-0064/inputs/`.

## Observations

| Comparison | Result |
|---|---|
| Batch traces and invariant reports | 16 of 16 files identical |
| Batch predictions under the rc.3 name | differ only by the other line's `exit-code` property and `wait_exit_code` measurement |
| Service scenarios both can express | 14 of 19 |
| … outcomes, replica starts, shared measurements, shared checks | the same in 14 of 14 |
| … `restarts` | the same in 7, different in 7 |
| rc.9 differentials recomputed (JSON) | 38 of 38 identical, by both builds |

The five that only one side can express: four use `health` or `max_backoff`
(this branch only), one uses `start_fails_until` (the other line only).

**The `restarts` differences are one rule.** rc.3 counts exits. rc.4 also counts
lost workers and replicas running when the coordinator restarted. In all seven, the
gap equals `replica_losses + replicas_stopped_by_restarts`, as this branch measures
them.

**One case where rc.4 does not count such a stop.** In
`service-coordinator-kill-before-commit` a coordinator restart stops a replica
and both models report 0. The start was not yet on disk, so rc.4 does not know the
replica ran. That is CM13-04, already recorded in the other line's rc.4 ADR.

## Analysis and limitations

- **What this supports.** The two readings of the shared rules (backoff, placement,
  leases, coordinator restarts) agree wherever they were compared. They were written
  by different sessions, but by the same assistant, so the agreement is weaker than
  two independent readers would give.
- **Few distinct schedules.** Every scenario has jitter 0 and loss 0. Except in
  `service-commit-fails`, where commits fail at random, the 20 seeds repeat one
  schedule. The 14 agreements are about 14 schedules, not 280.
- **A difference found later.** [EXP-0065](EXP-0065-baseline-before-the-merge.md)
  found that the two models time a replica's run differently, which matters within about
  two ticks of 60 seconds. No scenario here comes that close.
- **Not compared.** Health checks, `max_backoff`, failed starts, and rc.5 to rc.9's
  own rules, which only one side has.
- **Now a test.** `rust/tests/model_pairs.rs` repeats the service comparison on the merged
  model ([EXP-0066](EXP-0066-one-model-same-outputs.md)).
- **Simulated results only.** Nothing here is evidence about ComputeMesh.

## Run history

- 2026-12-22, discarded: the first batch comparison compared two identical usage
  errors, because the output directory was missing. Repeated properly.
- 2026-12-22, discarded: the first recomputation of the rc.9 differentials listed
  `run-10` before `run-2`, which changes their order. Repeated in run order.

# Differential scenarios and fixtures (ADR-0052, D1)

The files name `computemesh-1.2.1`. Changing only `model` to `computemesh-1.3.0-rc.3` gives the same rules read
against ComputeMesh 1.3.0-rc.3 (`101532e`), so that predictions name that revision (ADR-0053 E1, EXP-0053).
Those files are in `1.3.0-rc.3/`, with the same names; the ComputeMesh harness on rc.3 carries their digests
(ADR-0053 E2).

The scenario files are the first scenario families of
[ADR-0052](../../docs/05-decisions/0052-computemesh-real-system-differential.md) §4. There is one for each area:

| File | Area |
|---|---|
| `cancel-running.json` | cancellation |
| `worker-kill.json` | worker loss |
| `stale-partition.json` | stale leases |
| `publish-restart.json` | artifact publication |
| `worker-stop.json` | worker loss (D3): a frozen worker, `SIGSTOP` then `SIGCONT` in the real run. The model has no pause and models it as a partition of the worker. Unlike a partitioned worker, a frozen one runs no timer of its own. |
| `worker-loss-bound.json` | worker loss, proposed ([ADR-0053](../../docs/05-decisions/0053-computemesh-1.3-differential-campaign.md)): the only worker is killed five times while it runs the one task; the task fails at the 5-loss bound. |
| `cancel-then-worker-kill.json` | cancellation crossed with worker loss, proposed (ADR-0053): a worker is killed one tick after the cancel; nothing is requeued. |

`chronos predict FILE DIR` turns one into a `chronos-prediction/1` file.

`1.3.0-rc.3/` also holds the seven service scenarios of ADR-0053 §4.4 (E4). Only the `computemesh-1.3.0-rc.3` model
takes a `service` workload entry or the `replica-exit`, `health-fail` and `health-pass` faults:

| File | Fault |
|---|---|
| `replica-crash.json` | a replica's process dies (`replica-exit`) |
| `replica-crash-loop.json` | a replica that exits at once (`run_ticks` 2) |
| `replica-unhealthy.json` | probes fail past the threshold, then pass again |
| `replica-worker-kill.json` | a worker crash, then a recovery |
| `replica-coordinator-restart.json` | a coordinator crash, then a recovery |
| `replica-stale-report.json` | a worker partition past the eviction, with failing probes, then a heal |
| `service-stop.json` | `cancel` of the service job (`cmesh service stop`) |

`computemesh-1.3.0-rc.3+m2` is model revision 2 of the same reading
([ADR-0054](../../docs/05-decisions/0054-computemesh-rc3-model-revision-2.md)): s1 also judges the replicas a
coordinator restart stopped. The files here keep naming `computemesh-1.3.0-rc.3`, because the harness carries their
digests; `chronos predict FILE DIR model=computemesh-1.3.0-rc.3+m2` reads one under m2 and keeps its SHA-256
([EXP-0059](../../docs/06-experiments/EXP-0059-computemesh-rc3-m2.md)).

`1.3.0-rc.3/cancel-then-late-worker-kill.json` is the guard of E6-1
([ADR-0055](../../docs/05-decisions/0055-computemesh-cancel-kill-sweep.md) D3): the same cancel, with the worker killed
ten ticks later, well outside the model's one-tick resolution, so that `h4-no-orphans` stays strict there.

`1.3.0-rc.3/sweeps/` holds reviewed `chronos-sweep/1` files (ADR-0055). Each names one scenario by file name and
SHA-256, one of its faults exactly as written, offsets of at most one tick either way (0 always among them), the
decision record that allowed it, and the reason. `chronos predict FILE DIR sweep=SWEEP` runs every seed at every offset
and writes `<name>-swept-prediction.json`, which records the sweep file and keeps each offset's own counts. The scenario
file, and so the digest the harness carries, is not changed. A sweep file is a widening of a prediction: it needs its
own decision record, and ADR-0052 §7 forbids one that only absorbs a discrepancy with another explanation.

| Sweep file | Fault moved | Offsets | Decision |
|---|---|---|---|
| `cancel-then-worker-kill.json` | the kill of `n3` at tick 61 | 0, +1 | ADR-0055 (E6-1) |

A probe's outcome is a scheduled fault: from its tick on, the probes of that replica fail or pass. The real probe is
worker-local, and the model does not run it.

`worker-kill-fixture-v2.json` is a `chronos-observation/2` fixture (ADR-0053 E3). It adds each run's `exit_codes`
(the exit status of `cmesh wait`, by job) and `harness_only` properties, which `compare` answers with `not_modelled`.

The three `worker-kill-fixture-*.json` files are **hand-written fixtures**, and no process ran to produce them. Their
`evidence_class` says `fixture (hand-written, no real run)`. They exist so that `compare` can be tested on every verdict
without a real run. They say nothing about ComputeMesh. Real observations come from the harness in ComputeMesh's tree
(`tests/differential/`, a draft pull request). Its first run is EXP-0048, with the data in
`docs/06-experiments/data/exp-0048/`.

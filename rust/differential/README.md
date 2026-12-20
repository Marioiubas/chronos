# Differential scenarios and fixtures (ADR-0052, D1)

The four scenario files are the first scenario families of
[ADR-0052](../../docs/05-decisions/0052-computemesh-real-system-differential.md) §4. There is one for each area:

| File | Area |
|---|---|
| `cancel-running.json` | cancellation |
| `worker-kill.json` | worker loss |
| `stale-partition.json` | stale leases |
| `publish-restart.json` | artifact publication |
| `worker-stop.json` | worker loss (D3): a frozen worker, `SIGSTOP` then `SIGCONT` in the real run. The model has no pause and models it as a partition of the worker. Unlike a partitioned worker, a frozen one runs no timer of its own. |

`chronos predict FILE DIR` turns one into a `chronos-prediction/1` file.

The two `worker-kill-fixture-*.json` files are **hand-written fixtures**, and no process ran to produce them. Their
`evidence_class` says `fixture (hand-written, no real run)`. They exist so that `compare` can be tested on every verdict
without a real run. They say nothing about ComputeMesh. Real observations come from the harness in ComputeMesh's tree
(`tests/differential/`, a draft pull request). Its first run is EXP-0048, with the data in
`docs/06-experiments/data/exp-0048/`.

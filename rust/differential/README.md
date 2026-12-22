# Differential scenarios and fixtures (ADR-0052, D1)

The scenario files are the first scenario families of
[ADR-0052](../../docs/05-decisions/0052-computemesh-real-system-differential.md) §4. There is one for each area:

| File | Area |
|---|---|
| `cancel-running.json` | cancellation |
| `worker-kill.json` | worker loss |
| `stale-partition.json` | stale leases |
| `publish-restart.json` | artifact publication |
| `worker-stop.json` | worker loss (D3): a frozen worker, `SIGSTOP` then `SIGCONT` in the real run. The model has no pause and models it as a partition of the worker. Unlike a partitioned worker, a frozen one runs no timer of its own. |
| `worker-loss-bound.json` | worker loss ([ADR-0053](../../docs/05-decisions/0053-computemesh-1.3-differential-campaign.md)): the only worker is killed five times while it runs the one task; the task fails at the 5-loss bound. |
| `cancel-then-worker-kill.json` | cancellation crossed with worker loss (ADR-0053): a worker is killed one tick after the cancel; nothing is requeued. |

Every file names the model `computemesh-1.2.1`. For a prediction of ComputeMesh 1.3.0-rc.3, copy the file with
`"model": "computemesh-1.3.0-rc.3"` (ADR-0053 E1): the batch rules are the same, and the prediction then carries
rc.3's revision, so `compare` accepts only observations of `101532e`.

`rc4/` holds the same batch scenarios with `"model": "computemesh-1.3.0-rc.4"` (ADR-0054). A test keeps each one equal
to its 1.2.1 file with only the model changed. Their predictions carry rc.4's revision `0ed3df1`. `rc4/service-*.json` are
the service scenarios of ADR-0054 F2, which only the rc.4 pin models. They are
judged by `s3-restart-accounting`, the restart contract read from rc.4's docs.
`service-coordinator-kill-before-commit` is CM13-04.

`rc5/` (ADR-0055) holds the same 11 files with `"model": "computemesh-1.3.0-rc.5"`
(revision `7dfe920`) and four more service scenarios:
`service-worker-kill-before-start`, `service-coordinator-kill-before-start`, `service-worker-kill-while-committing` and
`service-commit-fails`. Under rc.5 a replica's `Assign` is held until its start
record commits. The services are judged by `s3b-restart-bound`
(`starts − 1 ≤ restarts ≤ starts − 1 + k`, where k is the number of committed
dispatches that never started, read from the trace and reported as
`unstarted_dispatches`).

`rc6/` (ADR-0056) is `rc5/` with `"model": "computemesh-1.3.0-rc.6"` (revision
`f5f01e2`, frozen as `candidate/1.3.0-rc.6`; the CM13-05 fix) and nothing else changed; a test keeps it so. Only
`service-worker-kill-while-committing` predicts differently: the lost worker was
never sent the `Assign`, so `restarts` is 0 and `s3b-restart-bound` holds.

`rc7/` (ADR-0057) is `rc6/` with `"model": "computemesh-1.3.0-rc.7"` (revision
`aceac04`, frozen as `candidate/1.3.0-rc.7`; the CM13-06 fix), plus
`service-start-fails.json`: the cluster key `start_fails_until` makes every
replica `Assign` before that tick fail before its process starts (85, as in the
rc.7 harness). rc.7 counts no restart for those tries (`service_restarts` 0,
`not_started_attempts` 4); they were answered, so they are not in k
(`unstarted_dispatches` 0).

`rc9/` (ADR-0062) is `rc7/` with `"model": "computemesh-1.3.0-rc.9"` (revision
`e4a7c96`, frozen as `candidate/1.3.0-rc.9`; rc.7's code), plus three scenarios
that stop a service: `service-stop-during-backoff` and
`service-two-replicas-backoff`, where `restarts` is one ahead per waiting replica,
and the control `service-stop-while-running`. They are judged by
`s3c-restart-bound`, rc.9's bound per replica: `starts − 1 ≤ restarts ≤
starts − 1 + k`, or `≤ starts + k` while a restart is due but not started.

`chronos predict FILE DIR` turns one into a `chronos-prediction/1` file.

The two `worker-kill-fixture-*.json` files are **hand-written fixtures**, and no process ran to produce them. Their
`evidence_class` says `fixture (hand-written, no real run)`. They exist so that `compare` can be tested on every verdict
without a real run. They say nothing about ComputeMesh. Real observations come from the harness in ComputeMesh's tree
(`tests/differential/`, a draft pull request). Its first run is EXP-0048, with the data in
`docs/06-experiments/data/exp-0048/`.

ADR-0053 E3 (ADR-0054 F4): under the 1.3 pins a prediction also carries the
invariant `exit-code` and the measurement `wait_exit_code`, derived from the
outcome (0 for `succeeded`, 2 for `failed` or `cancelled`). An observation may
list `harness_only` property ids, which `compare` reports as `not_modelled`,
never `agree`.

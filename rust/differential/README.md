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
| `worker-loss-bound.json` | worker loss ([ADR-0053](../../docs/05-decisions/0053-computemesh-1.3-differential-campaign.md)): the only worker is killed five times while it runs the one task; the task fails at the 5-loss bound. |
| `cancel-then-worker-kill.json` | cancellation crossed with worker loss (ADR-0053): a worker is killed one tick after the cancel; nothing is requeued. |

Every file names the model `computemesh-1.2.1`. For a prediction of ComputeMesh 1.3.0-rc.3, copy the file with
`"model": "computemesh-1.3.0-rc.3"` (ADR-0053 E1): the batch rules are the same, and the prediction then carries
rc.3's revision, so `compare` accepts only observations of `101532e`.

**Decision numbers inside `rc4/` to `rc9/`.** Those files were written on another branch, where "ADR-0054" and
"ADR-0055" were its rc.4 and rc.5 decisions. Here they are
[ADR-0060](../../docs/05-decisions/0060-computemesh-1.3.0-rc.4-differential-campaign.md) and
[ADR-0061](../../docs/05-decisions/0061-computemesh-1.3.0-rc.5-model.md). The files keep the old numbers, because
predictions record their SHA-256; in the rest of this note and of the repository ADR-0054 and ADR-0055 are the rc.3
decisions below. One model runs every version, by a table of rules
([ADR-0063](../../docs/05-decisions/0063-one-computemesh-services-model.md)).

`rc4/` holds the same batch scenarios with `"model": "computemesh-1.3.0-rc.4"` (ADR-0060). A test keeps each one equal
to its 1.2.1 file with only the model changed. Their predictions carry rc.4's revision `0ed3df1`. `rc4/service-*.json` are
the service scenarios of ADR-0060 F2. They are
judged by `s3-restart-accounting`, the restart contract read from rc.4's docs.
`service-coordinator-kill-before-commit` is CM13-04.

`rc5/` (ADR-0061) holds the same 11 files with `"model": "computemesh-1.3.0-rc.5"`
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

`rc9-m2/` ([ADR-0064](../../docs/05-decisions/0064-computemesh-rc9-service-checks.md) C2) is for
`"model": "computemesh-1.3.0-rc.9+m2"`: rc.9 with the service checks s1 to s6 beside `s3c`. It holds rc.3's seven
service scenarios with only the model changed, and three new ones:

| File | What happens |
|---|---|
| `service-stop-while-held.json` | the service is stopped while its first start waits for a slow disk; nothing ever runs |
| `replica-unhealthy-commit-fails.json` | a replica is killed as unhealthy while a quarter of the commits fail |
| `replica-unhealthy-coordinator-restart.json` | the coordinator is down between an unhealthy kill and the next start |

rc.9's twelve service files are not copied: `chronos predict rust/differential/rc9/FILE DIR
model=computemesh-1.3.0-rc.9+m2` reads them under the new name and keeps their SHA-256.
Predictions: [EXP-0067](../../docs/06-experiments/EXP-0067-computemesh-rc9-m2-predictions.md).

`1.3.0/` ([ADR-0065](../../docs/05-decisions/0065-computemesh-1.3.0-service-campaign.md)) is for
`"model": "computemesh-1.3.0"`, the released revision, with rc.9+m2's rules. It holds rc.3's seven and rc.9's twelve
service scenarios with only the model changed, and four of its own:

| File | What happens |
|---|---|
| `service-stop-while-held.json` | the service is stopped while its first start waits for a held disk; nothing ever runs |
| `replica-unhealthy-commit-held.json` | after an unhealthy kill, the next start's record fails once and is tried again |
| `replica-unhealthy-coordinator-restart.json` | as in `rc9-m2/`, without the slow commits |
| `service-stop-not-saved.json` | a stop fails to commit, then the coordinator restarts; **s1 is predicted to fail** (finding C1-1) |

Only this name takes the two faults of the held disk, `{"at": T, "kind": "commit-hold"}` and
`{"at": T, "kind": "commit-release"}`. In between, another process has the write lock of the coordinator's `state.db`.
A commit waits 20 ticks (5 s), then each batch is tried once more on its own for 20 ticks, and then fails. Every hold
needs a release, and the coordinator may not start or lose power in between.
Predictions: [EXP-0068](../../docs/06-experiments/EXP-0068-computemesh-1.3.0-predictions.md).

`chronos predict FILE DIR` turns one into a `chronos-prediction/1` file.

`1.3.0-rc.3/` also holds the seven service scenarios of ADR-0053 §4.4 (E4). Only the `computemesh-1.3.0-rc.3`
names take the `replica-exit`, `health-fail` and `health-pass` faults and a service's `health` block; rc.4 and later
write a replica's exit as an `exit` workload entry:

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

ADR-0060 F4 (the other branch's ADR-0053 E3): from rc.4 on a prediction also carries the
invariant `exit-code` and the measurement `wait_exit_code`, derived from the
outcome (0 for `succeeded`, 2 for `failed` or `cancelled`). A `chronos-observation/1` file may
list `harness_only` property ids at its top (the rc.4 harness did; `/2` gives them in each run), which `compare` reports as `not_modelled`,
never `agree`.

## CodeProof's log (ADR-0069 L3)

`codeproof-1.0.0-rc.5/` holds the 33 scenarios of the [campaign](../campaigns/codeproof-1.0.0-rc.5-log.json) on CodeProof at `17f3220`, under the model
`codeproof-log-1.0.0-rc.5`. The 16 files in `../scenarios/codeproof/` are the model's own first scenarios and are not part
of the campaign.

- **Each file says what was known.** Its description begins with "Known", and the trial that showed it, or with "Not tried.".
- **Pauses fix the order.** Every step takes 1 to 4 ticks, by the seed, and each pause is far longer than a whole command. 30
  scenarios give one result for all 1,000 seeds.
- **`no-delay-*` leave the order open.** Their steps take 1 to 21 ticks, and two of the three predict several results.
- **Clocks change only between commands**, because a harness can set a process's clock only when it starts it.

The predictions are in `docs/06-experiments/data/exp-0075/predictions/` and may not change
([EXP-0075](../../docs/06-experiments/EXP-0075-codeproof-log-predictions.md)).

## NeuralSurgeon's small failures (ADR-0073 N5)

`neuralsurgeon-run-small/` holds eight failures that `chronos minimize` made from scenarios of the campaign on NeuralSurgeon. All fail at `6f4e202`, and none at
`afa2700`. Five of them are entries of the [corpus](../corpus/). The predictions are in `docs/06-experiments/data/exp-0105/predictions/`, and neither they nor the scenarios may change
([EXP-0105](../../docs/06-experiments/EXP-0105-neuralsurgeon-campaign-triage.md)).

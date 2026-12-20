---
title: "EXP-0056 — Services in the computemesh-1.3.0-rc.3 model (ADR-0053 E4)"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0056 — Services in the computemesh-1.3.0-rc.3 model (ADR-0053 E4)

Milestone E4 of
[ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md). The question:
can the `computemesh-1.3.0-rc.3` model run services, as ComputeMesh 1.3.0-rc.3 documents and
implements them, and can its checker test s1–s6 and s8 of §4.4? And can it do so without
changing one byte of any batch output?

## Kind of evidence

- **Modelled behaviour and simulated results only.**
  - The model is a reading of ComputeMesh's source at `101532e`: `src/scheduler.rs`,
    `src/service.rs`, `src/protocol.rs`, `src/coordinator.rs` and `docs/services.md`.
  - It is not ComputeMesh's code.
- **No ComputeMesh process ran for E4.** Nothing here is an observation of ComputeMesh or a
  measurement on hardware.
- The predictions below are what E5's harness runs will be compared with. They are not
  acceptance evidence, operational or otherwise.

## What was built

The code is in `rust/src/computemesh/` (commit `f0f1320`).

### The model

- **Replicas restart** (`scheduler.rs`).
  - A replica that exits, however it exits, gets one more attempt.
  - It is pending again after `restart_backoff`. That is 1 s after a run of 60 s or more;
    after each quick exit the wait doubles, up to `max_backoff`.
  - It has no attempt limit and no loss bound.
  - A lost replica goes back to the front of the queue at once.
  - A cancel also stops the replicas that are waiting out a backoff.
- **Housekeeping places due replicas** (`coordinator.rs`). Every 15 ticks it dispatches
  when a restart is due.
- **Health** (`worker.rs`).
  - Without a check, a worker reports a replica Ready at once.
  - With one, it reports Starting first, then probes every `min(interval, 1 s)` until the
    replica is Ready. After that it probes every interval.
  - A pass sets Ready. A failure while Ready sets Unhealthy.
  - Failures while Starting inside `start_period` do not count.
  - `threshold` failures in a row kill the replica, which is an exit.
  - The probe's outcome is a scheduled fault, `health-fail` or `health-pass` for a job and
    slot, because the real probe is worker-local.
- **Reports are fenced.** `set_replica_status` takes a report only from the worker that
  holds the replica, under its exact lease, while it runs.
- **The service view.**
  - `endpoints` are the replicas that are running and Ready, given as leases, not as
    addresses.
  - `restarts` is the sum of the replicas' attempts, as `Job::view` computes it at rc.3.
  - The model notes the view (`ServiceView`) each time it changes.
- **Inputs, faults and storage.**
  - A `SubmitService` input.
  - A `replica-exit` fault: the replica's process dies.
  - The disk row keeps the service spec, so a restore keeps it.
- **Scenarios.**
  - Only `computemesh-1.3.0-rc.3` scenarios take a `service` workload entry or the three new
    fault kinds. A `computemesh-1.2.1` file is refused.

### The checker

The checker is `service_check.rs`. It rebuilds holders, leases, accepted reports, restart
backoffs and probe outcomes from the trace and the fault list.

It has its own copies of the backoff and of the health state machine. They are written from
rc.3's source, not shared with the model, so a slip in the model's copy shows as a
violation.

| Id | Kind | Checked |
|---|---|---|
| s1 | invariant | A replica never ends Succeeded or Failed. It is Cancelled only with its service. A lost replica is placed again within a housekeeping period while a worker has room. |
| s2 | invariant | A replica that exits is placed again no sooner than its backoff and, while a worker has room, within a housekeeping period after it. |
| s3 | invariant | Each view's endpoints are exactly the held, running replicas whose last accepted report is Ready. |
| s4 | invariant | A report is accepted exactly when the fence lets it through. |
| s5 | invariant | Each run's reports and its kill are what its probes give. |
| s6 | invariant | A cancelled service is never placed again. Every replica it held ends, and its endpoints are empty, once it has had time to settle: `WORKER_IDLE` + `EVICTION` + one housekeeping period. |
| s8 | hypothesis | `restarts` counts every stop that needed a new run: exits, replicas lost with their worker, and replicas stopped by a coordinator restart. |

- s7 is harness-only. It does not appear here, and `compare` gives it `not_modelled` (E3).
- A run with a service adds s1–s6 and s8 to its report, its limitations, and these
  measurements:
  - `services`, `replica_runs`;
  - `replica_exits`, `replica_losses`, `replicas_stopped_by_restarts`;
  - `replica_restarts` (the checker's count), `reported_restarts` (the last view's sum),
    `health_kills`.
- A replica's run also counts for the existing h4 (orphans) and the overlap measurements.
- A run without a service reports exactly what it did before E4.

## The §4.4 scenarios

They are in `rust/differential/1.3.0-rc.3/`: two workers of two slots, jitter 0, no loss.
The service is submitted at t=5.

The table gives one seeded run each: seed 1, with `chronos scenario`. The data is in
`data/exp-0056/services-seed1.csv`. It names each trace by its SHA-256 and lists the other
checks. The `restarts` columns are the checker's count and what the view shows.

| Scenario | Fault | s1–s6 | s8 | Other | restarts counted / shown | Health kills |
|---|---|---|---|---|---|---|
| `replica-crash` | `replica-exit` of replica 0 at t=100 | pass (s6 not exercised) | holds | — | 1 / 1 | 0 |
| `replica-crash-loop` | one replica that exits after 2 ticks, `max_backoff` 30 | pass (s6 not exercised) | holds | — | 9 / 9 | 0 |
| `replica-unhealthy` | probes fail from t=100 to t=200 (1 s interval, threshold 3, start period 2 s) | pass (s6 not exercised) | holds | — | 3 / 3 | 3 |
| `replica-worker-kill` | worker n2 crashes at t=100 and recovers at t=200 | pass (s2, s6 not exercised) | **fails** | h4 fails: n2's replica runs on as an orphan | 1 / 0 | 0 |
| `replica-coordinator-restart` | coordinator crashes at t=100 and recovers at t=140 | pass (s1, s2, s6 not exercised) | **fails** | — | 2 / 0 | 0 |
| `replica-stale-report` | n2 cut off from t=100 to t=170, with failing probes | pass (s6 not exercised) | **fails** | — | 9 / 8 | 9 |
| `service-stop` | the service is cancelled at t=100 | pass (s2 not exercised) | holds | — | 0 / 0 | 0 |

`chronos predict` over seeds 1–20 gives one outcome per scenario, in 20 of 20 runs. The
files are in `data/exp-0056/predictions/`, summarised in
`data/exp-0056/predictions-summary.csv`. The outcomes:

- `RR` for each scenario with two replicas that keeps running;
- `P` for the crash loop, which is waiting out a backoff at t=600;
- `R` for the unhealthy replica;
- `CC` for the stopped service.

s8 is predicted to fail in exactly the three scenarios where D-1 says rc.3 does not count a
restart: a lost worker, a coordinator restart, and the partition's lost replica. This is the
model's prediction of the documentation divergence that
[EXP-0052](EXP-0052-computemesh-1.3-preliminary-findings.md) spot-checked on a real rc.3. It
is not a new observation of ComputeMesh.

## Batch outputs unchanged

The binary built before E4 and the one after it were run on all 26 ComputeMesh scenario
files: the seven `rc3-scenarios` of EXP-0053, the seven batch files in each of
`rust/differential/` and `rust/differential/1.3.0-rc.3/`, the three in `rust/scenarios/`,
and the two in the benchmark results. Each ran `scenario` and `predict`, 52 commands, every
one exiting 0.

The comparison covers 78 output files: reports, traces and predictions. Evidence manifests
are left out, because they carry the build. All 78 are byte-identical. The table is
`data/exp-0056/batch-outputs-unchanged.csv`.

## Commands and results

From `rust/`, with the toolchain at `/root/.cargo/bin`, Linux:

| Command | Result |
|---|---|
| `cargo test --release` | 659 passed, 1 ignored; parity 82 passed. Of these, 18 are new, in `computemesh/service_tests.rs`. |
| `cargo clippy --release --all-targets` | 0 warnings |
| `cargo fmt --check` | clean |
| `chronos scenario 1.3.0-rc.3/NAME.json DIR`, for the seven scenarios | exit 0 each, as in the table |
| `chronos predict 1.3.0-rc.3/NAME.json DIR`, for the seven | exit 0 each; files built at `f0f1320`, tree clean |
| `chronos verify-evidence data/exp-0056/predictions` | 7 of 7 verified |
| the batch byte-identity run above | 78 of 78 identical |
| `java tools/Chronos.java verify` | PASS |

The new tests:

- **The scheduler, after rc.3's own tests.**
  - The backoff's values.
  - A replica that exits waits out a doubling backoff with a new lease, and a stable run
    resets it.
  - Twelve losses, and the replica is still pending.
  - Reports are fenced, and they build the endpoints and `restarts`.
  - A cancel stops replicas waiting out a backoff.
- **The reader.**
  - Services and the new faults are refused under `computemesh-1.2.1`.
  - Eight malformed entries are refused.
  - A service resolves its defaults in seconds and runs the same twice.
- **The scenarios.**
  - All seven hold every invariant.
  - Their failing hypotheses are exactly the ones in the table.
  - s7 is never among their checks.
  - A batch scenario has the 15 checks and nothing more.
- **Each check against a broken trace.** The trace of a passing run is changed so that it
  breaks one rule, and that check then fails:
  - s1: a Failed replica, and a lost replica never placed again;
  - s2: a restart before its backoff, and none after it;
  - s3: an endpoint added;
  - s4: an accepted report flipped;
  - s5: a missing Unhealthy report, a kill the probes do not call for, and a kill removed;
  - s6: aborts removed, and endpoints shown after the stop;
  - s8: `restarts` off by one.

  Every check also passes on all seven unchanged traces.

## Limitations

- **The probe is not modelled.**
  - A probe's outcome is whatever the scenario schedules, and it answers at once.
  - The probe's own timeout, the `http` and `tcp` kinds, and exec checks are not modelled.
  - Exec checks are s7's subject, and s7 is harness-only.
- **An endpoint is a lease, not an address.** Ports and `endpoint` strings are not
  modelled. s3 compares sets of leases, and E5's harness has to map the real endpoints to
  replicas.
- **The replica's command is not run.**
  - A replica either runs until it is stopped, or exits with a failure after `run_ticks`.
  - An exit with status 0 is not scheduled: rc.3 treats it as an exit like any other.
- **s4's refusals are not exercised.** In the model a report can reach the coordinator only
  over the session that holds the lease. A partition past the eviction, or a coordinator
  restart, resets the session first, so no refusal was produced. s4 is shown to fail on a
  changed trace and holds on 16 reports in `replica-stale-report`. A real refusal, if E5
  sees one, would be new evidence.
- **The predictions do not vary.** The scenarios have jitter 0, so the 20 seeds give the
  same run. That matches the earlier differential scenarios. E5's ten real runs are where
  the variation is.
- **s8 is a hypothesis.** It encodes the documented "RESTARTS shows the total" as the
  checker reads it. Its failures are predictions of D-1 on rc.3. rc.4 (`97c4198`) counts
  every restart and is not pinned.
- **One reading.** The model and the checker were both written by the agent from the same
  reading of rc.3. Independent copies inside Chronos catch slips; they do not catch a
  misreading. The re-read has not been reviewed independently: that is CodeProof's or a
  reviewer's.

## Next

E5: the campaign. The harness on draft pull request Marioiubas/computemesh#17 writes
`chronos-observation/2`: `exit_codes`, s7 as harness-only, and these seven service
scenarios. Ten runs per scenario on Linux. macOS needs the owner's host. Milestone runs
keep their artifacts 90 days.

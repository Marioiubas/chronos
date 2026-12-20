---
title: "ADR-0053 — A differential campaign against ComputeMesh 1.3.0-rc.3 (E1–E6)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0053 — A differential campaign against ComputeMesh 1.3.0-rc.3 (E1–E6)

**Status: accepted** by the owner on 2026-12-20; E1 is done (see
[E1: the batch reading](#e1-the-batch-reading-of-v121101532e)). The work stays on
the branch `proposed/computemesh-1.3-differential` and its draft pull request.
Accepting it authorizes no merge, no push to any ComputeMesh branch, tag or
`candidate/*` ref, and no change to CodeProof acceptance pins, Alpha 001,
Noetform Assurance, or the pinned Sandbox integration. The questions at the end
stay open: E2 waits on Q1 and Q2.

Two first scenarios and one test are on this branch (see
[What is on this branch](#what-is-on-this-branch)). They use the existing
`computemesh-1.2.1` model and change no existing output.

## Context

**The request.** ComputeMesh 1.2.3 is released. Its candidate 1.3.0-rc.3
(`101532e42e9cbb011858aa4f836abb805122bd1b`, branch `rc/1.3`) awaits fresh CI
and independent review. rc.3 fixed CM13-01: an exec health check now ends its
whole process tree. The owner's independent review asked to "Coordinate the
Chronos differential campaign for cancellation, worker loss, stale leases,
service recovery and artifact publication."

**What Chronos has done already.** [ADR-0052](0052-computemesh-real-system-differential.md)
built and ran D1–D5 against `v1.2.1` (`4108eea`):

- `predict` and `compare`, and the formats `chronos-prediction/1`,
  `chronos-observation/1` and `chronos-differential/1`;
- five scenarios: `cancel-running`, `worker-kill`, `worker-stop`,
  `stale-partition`, `publish-restart`;
- a harness in ComputeMesh's tree, `tests/differential/` on
  `claude/differential-harness` (`3114ac3`, cut from `v1.2.1`), the draft pull
  request Marioiubas/computemesh#16;
- 50 real runs at one harness revision: 550 `agree`, 10 `reproduced`, 0
  discrepancies (EXP-0051).

**What changes with rc.3.** ADR-0052 §2 requires a new revision to get its own
pin: the model is re-read, and a new model name is added under its own ADR.
`compare` refuses an observation whose revision differs from the prediction's.
So no rc.3 observation can be compared today.

**A read-only reading of `v1.2.1..101532e`.** The diff touches 27 files under
`src/` and `docs/` (+6,715, −218). Sorted by what the model describes:

| Area | What changed | Effect on the model |
|---|---|---|
| Batch jobs: leases, fencing, requeue, cancel, publication (`scheduler.rs`, `coordinator.rs`) | Additions only: services, `--isolation broker`, worker host addresses, GPU fields, replica status. The loss path gains one condition, `&& spec.service.is_none()`, on the 5-loss bound. | None found for batch jobs. This reading is to be confirmed by E1, not assumed. |
| Storage (`storage.rs`, `persist.rs`) | Schema version 4, with `min_version` 1.3.0. No table change. | None. |
| Worker (`worker.rs`, `runtime.rs`) | Task execution moved to `runtime.rs`. Ports and health checks for replicas. | None expected. The real runs are the check. |
| CLI | `computemesh.cli/v1` JSON (`--json`, `cli_json.rs`). `wait` exits 2 for a cancelled job, since 1.2.2. | New **observation channel**, not new behaviour. |
| Services (`service.rs`, new) | Replicas that restart forever, restart backoff, health checks, endpoints, lease-fenced `replica_status`, and the CM13-01 process-tree fix. | **Not modelled.** Needs new model work (E4). |

`src/scheduler.rs` is identical at rc.2 (`36f688d`) and rc.3. Between them only
`service.rs` and `worker.rs` changed (the CM13-01 fix).

**Constraints that stay in force.**

- Chronos opens no sockets and starts no processes (ADR-0045 §4).
- The Rust port uses the standard library only.
- Real tests belong to ComputeMesh's tree, under its review (ADR-0052 §1).
- Evidence classes stay distinct (ADR-0045 §3).
- Java v1.29 and every committed output stay unchanged.
- Chronos's material stays all rights reserved. No Chronos code goes into
  ComputeMesh or any other repository. The harness is ComputeMesh's own code,
  and exchanges files only.

## Decision

### 1. Pin rc.3 as a model of its own, and keep `computemesh-1.2.1` intact

- **A new model name.** `computemesh-1.3.0-rc.3`, with source
  `computemesh@101532e42e9cbb011858aa4f836abb805122bd1b (1.3.0-rc.3)`.
- **Batch rules are shared, not copied.** The batch-job rules of
  `computemesh-1.2.1` are reused only after a recorded re-read (E1) finds them
  unchanged. Every difference found becomes a parameter of the shared rules,
  never an edit of `computemesh-1.2.1`'s behaviour.
- **Committed outputs stay byte for byte.** `computemesh-1.2.1`'s predictions,
  benchmarks and fixtures do not change.
- **A different rc gets its own pin.** If the review produces rc.4, the pin
  moves by the same procedure. A prediction for rc.3 is never compared with an
  rc.4 run.

### 2. The observation channel: `computemesh.cli/v1`, exit codes and durable state

ADR-0052's harness read the client API through the text CLI. For rc.3 the
harness reads **only documented outputs**:

| Source | What is read | Used for |
|---|---|---|
| `cmesh job ID --json` | `job.state`, `finished`, `durable`, the per-state counts, `cancel_reason`; per task `status`, `attempts`, `worker`, `exit_code`, `error`, `replica`, `endpoint` | Outcomes (`JOB:LETTERS`), i5, i7, attempt numbering |
| `cmesh service list --json` | `state`, `replicas`, `ready`, `restarts`, `endpoints` | Service properties (§4.4) |
| `cmesh wait ID --json` and `submit --json --wait` | The document, and the **exit code**: 0 `succeeded`, 2 `failed` or `cancelled`, 1 `error` | A new property, `exit-code`, derived from the outcome (E3) |
| `cmesh cancel ID --json`, `service stop ID --json` | `kind: cancelled` and exit 0, only after the commit | i8 (acknowledgment follows commit) |
| A copy of the state directory, read after the coordinator has stopped | `state.db` jobs, tasks and pins; the artifact store's pins | i9, i10, i11, H2 (as in D2) |
| The process table, sampled every 100 ms | Every process in each task's, replica's and health check's process group | H4 orphans; the CM13-01 property (§4.4) |
| `cmesh fetch` | Published outputs and their digests | i10, H2 |

**Rules for this channel.**

- **The schema is checked.** A document whose `schema` is not exactly
  `computemesh.cli/v1` is refused, as IntelligenceOS's reader refuses it.
- **Text output is never parsed.** An observation never comes from the text
  output.
- **Some fields are not exposed.** `cli/v1` does not show leases or loss
  counts (json-output.md: "leases … are left out"). So i3, i4 and i6 stay
  proxies or partial, as ADR-0052's harness README says, and read
  `not_observable` where no proxy exists.
- **Durable state is read only after `durable: true`,** or after the
  coordinator has stopped.

### 3. What counts as a divergence

The verdicts stay those of ADR-0052 §3. A **divergence** is one of three
things, and each is triaged by ADR-0052 §7 before anyone calls it a defect:

1. **Model divergence.** A `discrepancy` verdict: the observed value lies
   outside the predicted set.
2. **Documentation divergence.** An observed fact that contradicts
   ComputeMesh's own documentation, whatever the model says. This is a fifth
   triage kind, **kind 5, a gap between ComputeMesh's code and its docs**. It is
   reported to the owner with the doc sentence and the observation, and never
   fixed by Chronos.
3. **Platform divergence.** The same scenario gives different verdicts on
   macOS and on Linux, where `platforms.md` says they behave alike.

### 4. The five areas

Each area lists:

- the **invariants**, with the checker's identifiers;
- the **failure schedules**, as model faults and their real counterparts;
- what is **compared**;
- how the **real side** runs;
- what is a **divergence**;
- what is **ready today**, and what needs new Chronos work.

The real side, for every area:

- separate `cmesh` processes on `127.0.0.1`, each with its own `--state-dir`;
- the rc.3 release binary for the host, checked against `SHA256SUMS`, once rc.3
  is published, or a local `cargo build --release --locked` at `101532e`;
- driven by the harness of E2;
- timings are ComputeMesh's defaults, so 1 tick = 250 ms, as in D2.

The in-process tests (`tests/mesh.rs`) stay a baseline. They cannot crash a
worker, so they cannot show orphans.

#### 4.1 Cancellation

| Item | Content |
|---|---|
| Invariants | i7 no requeue after cancel; i8 the acknowledgment follows the commit, through a restart; i5 one outcome per lease; final statuses all `C` |
| Schedules | `cancel-running` (cancel while 4 of 6 run); **`cancel-then-worker-kill`** (new, on this branch): cancel, then one tick later SIGKILL of a worker and a restart; cancel then a coordinator SIGKILL and restart |
| Compared | Outcome `1:CCCCCC`; `job.state = "cancelled"` and `cancel_reason: null`; the `wait` exit code **2**; no task process left after the abort; the cancel still holds after a restart |
| Real side | `cmesh cancel ID --json`, then `wait ID --json` |
| Divergence | Any task requeued or rerun after the cancel; `wait` exiting 0 (the 1.2.1 behaviour) or 1; a cancel lost to a restart; a task process alive after an abort that reached its worker |
| Ready | The model and the scenarios are ready. The exit-code property needs E3. Comparing with rc.3 needs E1 and E2. |

**A timing note on `cancel-then-worker-kill`.**

- **What the model predicts.** The crash lands before the abort reaches the
  worker, so the worker's 2 running tasks are orphaned (H4 fails, 2 orphaned
  runs, 20 of 20).
- **What may happen for real.** The abort may arrive first, and then nothing
  is orphaned.
- **How the run settles it.** The harness records which came first. If the
  abort did, the orphan count is triaged as kind 3, an under-specified
  prediction. It is not a defect.
- **What the scenario is about.** i7, the cancel's finality.

#### 4.2 Worker loss

| Item | Content |
|---|---|
| Invariants | i1 one holder; i2 capacity; i4 unique leases; i6 bounded counters (losses ≤ 5); requeue at the front; H4 no orphans (expected to fail on Unix, as documented) |
| Schedules | `worker-kill` (SIGKILL with tasks running, then a restart); `worker-stop` (SIGSTOP past the 15 s eviction, then SIGCONT); **`worker-loss-bound`** (new, on this branch): the only worker is killed five times while it runs the one task |
| Compared | Outcomes; `attempts` stays 0 through losses (losses use no attempt); `CMESH_ATTEMPT` (attempts + losses + 1) as each run's own record; the task `failed` after the fifth loss, with `wait` exiting 2; orphans in the process table |
| Real side | SIGKILL of a separate worker process, then a restart with the same `--name` and `--state-dir` |
| Divergence | A sixth run, or a task still `pending` after five losses; `attempts > 0` after losses only; a requeue behind waiting work; no orphan after a SIGKILL (the model and the docs both predict them on Unix) |
| Ready | `worker-loss-bound` is on this branch and predicts `1:F` in 20 of 20 runs, with 5 runs started and 5 orphaned. Comparing with rc.3 needs E1 and E2. |

#### 4.3 Stale leases and fencing

| Item | Content |
|---|---|
| Invariants | i3 stale results ignored; i4 unique leases; i5 one outcome per lease; run overlap (expected `reproduced` when a slot is free) |
| Schedules | `stale-partition` (a half-open relay past both timeouts, 15 s and 20 s, then a heal); `worker-stop`; and new for rc.3, a **stale replica report**: a frozen worker holding a ready replica resumes after eviction (§4.4) |
| Compared | Outcomes; overlap counts; per task `attempts` and `worker`; the late result's fate through the harness's i3 proxy: each task prints its `CMESH_ATTEMPT`, and the recorded result (`job --json --output`, `stdout_tail`) must carry the highest attempt number any of its processes ran under |
| Real side | The D2 relay; SIGSTOP/SIGCONT; workers join one at a time, in order (the D4 fix) |
| Divergence | A stale run's exit code or output shown as the task's result; a task with two terminal outcomes; an endpoint listed for a replica whose lease is gone |
| Ready | The scenarios are ready. Leases are not in `cli/v1`, so i4, which the 1.2.1 harness read partially, becomes `not_observable` unless E2 keeps another documented source. Comparing with rc.3 needs E1 and E2. |

#### 4.4 Service recovery (new: replica restart, health checks, endpoint closure)

**The documented contract** (`services.md`, `failure-semantics.md`,
`json-output.md`, `scheduler.rs`, `service.rs` at `101532e`). Proposed new
invariants, numbered after i11:

| Id | Property | Source |
|---|---|---|
| s1 | A replica that exits, for any reason, is started again with a **new lease** until the service is stopped. No loss bound applies to it. | services.md "Restarts"; `scheduler.rs` `replicas_survive_any_number_of_worker_losses` |
| s2 | The restart wait after an exit is 1 s after a stable run (60 s or more), then doubles for quick exits up to `--max-backoff`. | services.md; `restart_backoff` |
| s3 | `endpoints` = the replicas that are `running` **and** `ready`. A replica that turns unhealthy, exits, is stopped, or whose worker is lost leaves `endpoints` at once. | json-output.md "Job"; `scheduler.rs` view |
| s4 | `replica_status` is lease-fenced: only the worker holding the replica under its current lease changes its health or endpoint. | protocol.md `replica_status` |
| s5 | Health: failures count only after `--start-period`; `--health-threshold` failures in a row kill the replica, and that counts as an exit. | services.md "Health checks"; `service.rs` |
| s6 | `service stop` kills every replica's tree, releases its reservation, and nothing restarts; `wait` exits 2. | services.md "Stopping"; json-output.md |
| s7 | **CM13-01.** No process started by an exec health check outlives the check: not after a normal exit, a timeout, a stop, a replica exit, or the worker's connection ending. The exception is a deliberate escape (`setsid`), or a worker killed with SIGKILL. | failure-semantics.md "Exec health checks" |
| s8 | `restarts` counts every restart. | services.md: the RESTARTS column "shows the total" |

**Schedules.**

| Scenario | Fault | Real counterpart |
|---|---|---|
| `replica-crash` | The replica process exits | `kill -9` of the replica's process |
| `replica-crash-loop` | The replica exits at once, six times | A replica command that exits 1 |
| `replica-unhealthy` | The health check fails past the threshold | A `tcp` check against a replica that closes its port |
| `replica-worker-kill` | Worker `crash`, then `recover` | SIGKILL of the worker process, then a restart |
| `replica-coordinator-restart` | Coordinator `crash`, then `recover` | SIGKILL of the coordinator, then a restart on its state directory |
| `replica-stale-report` | Worker partition or pause past the eviction, then heal | The relay, or SIGSTOP/SIGCONT |
| `service-stop` | `cancel` of the service job | `cmesh service stop ID --json` |
| `exec-check-tree` | — (worker-local; not in the model) | `--health 'exec:sh -c "sleep 300 & exit 0"'`, then the process table |

**Compared:**

- `service list --json`: `ready`, `restarts`, `endpoints`, `state`;
- `job --json` per task: `replica`, `endpoint`, `attempts`;
- the process table, for replicas and checks;
- the `wait` exit code after a stop.

**Divergence:**

- any s1–s8 that fails;
- an endpoint listed after its replica left `ready`;
- a check's descendant alive after the check;
- a stopped service that restarts.

**Ready: no.** The model has no services. E4 adds them:

- a replica lifecycle: delayed restarts, crash streaks and the backoff;
- health states as reported events. The health probe itself is worker-local
  and modelled as a fault: an outcome per check that the scenario schedules;
- endpoints;
- `replica_status` fencing.

s7 is worker-local OS behaviour. Chronos does not model process groups, so s7
is a **harness-only property**. The comparison records it as observed against
the documentation, with the verdict `not_modelled`, never as `agree`. This is
the one new verdict E3 would add.

#### 4.5 Artifact publication

| Item | Content |
|---|---|
| Invariants | i10 only an accepted lease publishes; i11 no candidate after reconciliation; H2 published outputs match the record; i9 durable outcomes survive |
| Schedules | `publish-restart` (coordinator SIGKILL during results, `--durable-fsync`, restart); a worker killed during upload; a frozen worker after upload (its candidates are released) |
| Compared | `cmesh fetch` outputs and digests; pins in the copied state directory (`job:ID` versus `candidate:LEASE`); `durable: true` before fetching; a service refused with `--collect` at submit |
| Real side | As in D2, on rc.3 |
| Divergence | A `candidate:` pin left after a restart; a published output from a lease that was not accepted; outputs of a cancelled task published |
| Ready | The model and the scenario are ready. Comparing with rc.3 needs E1 and E2. |

### 5. Milestones

Each milestone is finished and verified before the next starts.

| Milestone | Content | Where | Needs |
|---|---|---|---|
| **E1** | The rc.3 pin: the batch-job reading of `v1.2.1..101532e` recorded file by file; the model name `computemesh-1.3.0-rc.3` sharing the batch rules; `predict` for every batch scenario under both names, with the same outcomes unless E1 found a difference | Chronos | this ADR accepted |
| **E2** | The harness on rc.3: a ComputeMesh branch from `rc/1.3` (or from `candidate/1.3.0-rc.3` once it exists) carrying `tests/differential/` from `3114ac3`, ported to read `computemesh.cli/v1` and the exit codes, and earning the revision `101532e` as D2 earned `4108eea`; macOS and Linux | ComputeMesh, as a new **draft** pull request (Q1) | E1; the owner's answer to Q1 |
| **E3** | `chronos-observation/1` gains the `exit-code` property and a list of harness-only properties with the verdict `not_modelled`, or `chronos-observation/2` if a version is needed; `compare` unchanged for older files | Chronos | E1 |
| **E4** | The services extension of `computemesh-1.3.0-rc.3`: the replica lifecycle, health states, endpoints, s1–s6 and s8 in the checker, the §4.4 scenarios | Chronos | E1, E3 |
| **E5** | The campaign: ten real runs of each scenario of §4.1–§4.5, on macOS (this host) and on Linux (CI or a cloud session; Docker is not usable here); one EXP note per area pair, as in D3 and D4 | both | E2–E4 |
| **E6** | Triage of every divergence by ADR-0052 §7 and kind 5 of §3; regression contracts drafted only for kind 4; documentation gaps reported to the owner; a summary EXP | both | E5 and the owner's review |

**What is ready to run now.**

- **Areas 1, 2, 3 and 5:**
  - Chronos's model side is ready on the `computemesh-1.2.1` model.
  - All four need the E1 pin before `compare` will accept an rc.3 observation.
  - They need the E2 harness port before a real observation exists.
- **Area 4:** needs E4. It is new Chronos work.

## What is on this branch

- **Two scenarios** in `rust/differential/`, both on the `computemesh-1.2.1`
  model, because batch rules are the same by the reading above:

  | Scenario | Prediction (20 seeds, simulated) |
  |---|---|
  | `worker-loss-bound.json` | Outcome `1:F` in 20 of 20; i6, i4, i5 hold; 5 runs started, 4 reruns, 5 orphaned runs |
  | `cancel-then-worker-kill.json` | Outcome `1:CCCCCC` in 20 of 20; i7, i3, i5 hold; 2 orphaned runs (see the timing note in §4.1) |

- **A test.** `proposed_rc3_campaign_scenarios_predict_what_computemesh_documents`
  in `rust/src/app/differential_run_tests.rs`. For each scenario it checks
  that:
  - two predictions are the same bytes;
  - the outcome and the named properties are as listed;
  - the evidence bundle verifies.

  Changing the expected status of i7 to `fails` made the test fail, as it
  should.
- **No change** to the model, the formats, the commands or any committed output.
- **E1, after acceptance.** The pin `computemesh-1.3.0-rc.3` and its two tests;
  see the next section.

## E1: the batch reading of `v1.2.1..101532e`

The diff `4108eea..101532e` was read for every file the model cites
(`src/coordinator.rs`, `hub.rs`, `persist.rs`, `protocol.rs`, `scheduler.rs`,
`storage.rs`, `worker.rs`). Every removed or changed line was read, and every
added line in a function the batch path runs.

| File | Change | Batch behaviour |
|---|---|---|
| `scheduler.rs` | `lose_worker` clears `replica` and `endpoint`, and fails a task at 5 losses only if `spec.service.is_none()`. `complete` returns early for services. `cancel` cancels pending replicas. `schedule` first moves due delayed replicas to the queue. `node_eligible` adds `services` and `isolation_served` conditions. | Unchanged. Each new branch needs a service or a non-native isolation; a batch job has neither, so `delayed` stays empty and `node_eligible` reduces to 1.2.1's test. |
| `worker.rs` | `Assign` builds a kill channel only for a service; `run_process` becomes `run_command` with an optional `kill`. Memory probing moves to `hardware.rs`. | Unchanged. A batch task gets `kill = None`, so the timeout, abort and lost-connection paths are 1.2.1's. Timers (heartbeat 3 s, idle 20 s, welcome 10 s, backoff 0.5–10 s) are untouched. |
| `coordinator.rs` | Housekeeping also dispatches when a replica restart is due. `Role::Worker` boxes its `NodeInfo`. A worker's host address is recorded. `ReplicaStatus` is handled. | Unchanged. The housekeeping branch needs a delayed replica; the rest is a type change or service-only. Ping 5 s, eviction 15 s, housekeeping 3.75 s are untouched. |
| `protocol.rs` | New features, fields (`service`, `isolation`, `broker`, GPU detail, CPU model) and `ReplicaStatus`. `uses_workspace` is also true for non-native isolation. | Unchanged for native batch tasks. The frames the model has keep their meaning. |
| `storage.rs` | Schema v4: no table change, a `min_version` of 1.3.0 so older coordinators refuse the database. | Unchanged. The model's durable state is the job table, not its schema number. |
| `persist.rs` | Two test fields. | Unchanged. |
| `hub.rs` | No change. | Unchanged. |

So the pin shares the batch rules with no parameter. Things this reading does
not cover: services and broker isolation (E4 and out of scope), and anything
outside the files above, which the model never read.

What the pin is:

- **The name.** `computemesh-1.3.0-rc.3`, with source
  `computemesh@101532e42e9cbb011858aa4f836abb805122bd1b (1.3.0-rc.3)`, as
  `computemesh::V1_3_0_RC3` beside `V1_2_1`. A scenario's `model` chooses the
  pin. Its name and source go into the report, the trace header, the
  prediction and the evidence; the rules are the same code.
- **The test `the_rc3_pin_predicts_every_batch_scenario_as_1_2_1_does`.** All
  seven batch scenarios in `rust/differential/` are predicted (20 seeds) under
  both names. With the pin's name, source and revision and the scenario hash
  put back, the two predictions are the same bytes.
- **The test `an_rc3_prediction_refuses_a_1_2_1_observation`.** `compare`
  refuses an observation of `4108eea` against an rc.3 prediction (ADR-0052 §2).
- **Committed outputs.** No file under `rust/benchmarks/`, `rust/scenarios/`,
  `rust/differential/` or `docs/06-experiments/data/` changes. The 82 parity
  tests and the 632 unit tests pass.

## A spot-check on a real binary, before the campaign

To find out whether area 4 holds surprises, one local run was made, outside
any harness.

**What was run.**

- **The binary.** The checksummed `cmesh 1.3.0-rc.2` release binary
  (`aarch64-apple-darwin`).
  - rc.3's binaries are not published yet.
  - `src/scheduler.rs` is identical at rc.2 and rc.3.
- **The mesh.** One coordinator and one 1-slot worker on `127.0.0.1`.
- **The service.** One replica of `python3 -m http.server {port}`, with
  `--health tcp`.
- **Evidence class.** An implementation test, ComputeMesh rc.2, on one local
  host. It is one run per step, not a campaign result.

| Step | Observed |
|---|---|
| Replica ready | `ready: 1`, `restarts: 0`, one endpoint |
| SIGKILL of the worker | The endpoint is gone at once and the state is `blocked` (`no workers connected`). The replica process kept listening on its old port (an orphan). |
| The worker restarted | A new replica on a new port, `ready: 1`, **`restarts: 0`** |
| `kill -9` of the replica process (control) | A new replica on a new port, **`restarts: 1`** |
| Coordinator SIGKILL and restart | The worker killed its replica, and a new replica runs on a new port. **`restarts` stayed 1.** |
| `service stop` | `kind: cancelled`. The replica's port closed, the service left `service list`, and `wait` exited 2. |

**What this suggests, for the owner and for E6:**

- **D-1, documentation divergence (kind 5, preliminary).**
  - **The docs.** services.md says a replica is started again when "its worker
    disconnected", and that RESTARTS "shows the total".
  - **The code.** `restarts` is the sum of task `attempts`
    (`scheduler.rs`, the `JobView` builder). A worker loss increments
    `losses`, not `attempts`. A coordinator restart increments neither.
  - **The effect.** Restarts caused by a worker loss or a coordinator restart
    are not counted.
  - **The status.** Seen once on rc.2, and the code path is identical in rc.3.
    It is reported here and not fixed.
- **D-2, documentation divergence (kind 5, from reading only).**
  - **The docs.** json-output.md defines Task `attempts` as "Failed attempts
    so far".
  - **The code.** For a replica, every exit increments it, a clean exit (code
    0) included.
  - **The status.** Not yet observed.
- **A documented fact, not a divergence.** A replica on a worker killed with
  SIGKILL keeps serving on its old port. The coordinator no longer lists it.
  failure-semantics.md documents orphans for tasks on Unix. services.md does
  not mention it for replicas, though a replica is where it matters most: the
  port stays open.

## Alternatives

- **Compare rc.3 runs with the `computemesh-1.2.1` prediction.**
  - This is cheaper, but it breaks ADR-0052 §2.
  - A disagreement would mix model error with code change.
  - Rejected.
- **Edit `computemesh-1.2.1` to describe rc.3.**
  - This would silently change committed predictions and benchmarks.
  - Rejected.
- **Skip the model for services and only test them in ComputeMesh.**
  - ComputeMesh's own tests already do this.
  - It gives no prediction to be wrong, and so no differential.
  - Kept only for s7, which Chronos cannot model.
- **Parse text output instead of `cli/v1`.**
  - Text is for people, and can change in any release.
  - Rejected now that a versioned schema exists.
- **Run the campaign on rc.2's published binaries.**
  - rc.2 lacks the CM13-01 fix, which is what s7 tests.
  - Used only for the spot-check above, and labelled as such.

## Consequences

**Benefits.**

- **The review gets checkable evidence** on the five areas it named.
- **Service recovery gets a model,** and so predictions that can be wrong.
- **The `cli/v1` channel is tested** from a second, independent reader.

**Costs and limits.**

- **E4 is the largest piece.** It is new model behaviour under a new model
  name.
- **Leases and losses are not in `cli/v1`.** i3, i4 and i6 stay proxies.
- **Process-group properties stay harness-only.**
- **A real run is an implementation test on one host.** It is not a
  production observation and not a benchmark.
- **Linux runs need CI or a cloud session.** Docker is not usable on this
  host.
- **Building ComputeMesh takes disk** (its locked crates). This host has about
  9 GB free.

**Reversal.**

- The two scenarios and the test can be deleted with no effect elsewhere.
- E1–E4 add names and fields without changing existing outputs.

## Validation

- **E1.** The reading is recorded file by file. Every batch scenario predicts
  the same outcomes under both model names, or the difference is explained.
  All committed outputs stay byte for byte.
- **E2.** ComputeMesh's own `cargo test` passes at the harness branch. Each
  fault mapping is shown again on rc.3, on macOS and on Linux.
- **E3, E4.** Hand-written fixtures, labelled as such, produce every verdict,
  `not_modelled` included. Each new check is shown to fail on a mutated trace.
- **E5, E6.** EXP notes record the commands, revisions, hosts, run counts and
  every verdict.

## Questions for the owner

1. **Where does the rc.3 harness live?**
   - **Recommended:** a new branch from `rc/1.3`,
     `claude/differential-harness-1.3`, as a new **draft** pull request in
     ComputeMesh, carrying `tests/differential/` forward from `3114ac3`.
   - The 1.2.1 harness PR (#16) stays as it is.
   - No `candidate/*` ref and no release branch is touched.
2. **Which binary is the "actual" side?**
   - **Recommended:** the published rc.3 release binaries, checked against
     `SHA256SUMS`, once rc.3's CI has produced them.
   - Until then, a local `--locked` build at `101532e`, recorded as such.
3. **Should a documentation divergence (kind 5, D-1 for example) go to
   ComputeMesh's review as a note,** or wait for E6?
4. **May Linux runs use a cloud session or CI?** Docker is not usable on this
   host.
5. **Q4 and Q5 of ADR-0052 still apply:**
   - who reviews regression contracts;
   - whether CI keeps observation files.

## Relationships

- **Extends** [ADR-0052](0052-computemesh-real-system-differential.md): §2 pins,
  §3 verdicts, §7 triage. **Adds** kind 5 and the verdict `not_modelled`.
- **Builds on** [ADR-0047](0047-computemesh-model.md) (the model) and
  [ADR-0048](0048-codeproof-acceptance-reports.md) (contracts).
- **Evidence so far:**
  - [EXP-0051](../06-experiments/EXP-0051-computemesh-differential-summary.md),
    on `v1.2.1`;
  - the spot-check above, one rc.2 run, not an EXP.
- **Supersedes nothing.**

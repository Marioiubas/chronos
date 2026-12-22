---
title: "ADR-0060 — A differential campaign against ComputeMesh 1.3.0-rc.4 (F1–F6)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-22
tags: [chronos]
---

# ADR-0060 — A differential campaign against ComputeMesh 1.3.0-rc.4 (F1–F6)

**Status: accepted** by the owner on 2026-12-22, for the model only, through
[ADR-0063](0063-one-computemesh-services-model.md) (question 4): it is the record of what was
built. It was numbered ADR-0054 on `proposed/computemesh-1.3.0-rc.4-differential`; scenario
files under `rust/differential/rc4/` to `rc9/` still use that number, because predictions record
their hashes. Its results were re-checked in
[EXP-0062](../06-experiments/EXP-0062-computemesh-rc4-rc7-independent-check.md) (predictions and
differentials reproduced byte for byte; no new real runs). The model has not had an
independent review.

**As proposed.** The work is on the branch
`proposed/computemesh-1.3.0-rc.4-differential`, stacked on ADR-0053's branch, and
on its draft pull request. F1 and F2 are done on that branch. Nothing here authorizes a
merge, a push to any ComputeMesh branch, tag or `candidate/*` ref, or a change
to IntelligenceOS, CodeProof acceptance pins, Alpha 001, Noetform Assurance, or
the pinned Sandbox integration.

## Context

The owner's independent review of ComputeMesh 1.3.0-rc.4 holds the candidate.
Its Chronos section asks for the following:

- **A model of its own.** Proceed with an rc.4 differential campaign, with a
  version-specific model pinned to the exact rc.4 commit.
- **A separate harness.** The harness is a separate draft pull request.
- **Priorities:**
  - cancellation;
  - worker loss;
  - fencing;
  - service recovery;
  - artifact publication;
  - the new crash-consistency defect, CM13-04.
- **Keep what exists.** Every earlier candidate model and observation stays.
- **Evidence.** Use checksummed candidate binaries. Keep successful, failed and
  inconclusive observation bundles alike.
- **An independent oracle.** Chronos predicts the intended contract. It does
  not redefine its oracle to match an implementation defect.

Facts:

- **The candidate.** rc.4 is `0ed3df1a42be0f71a21c2c16446e9127dac5c575`, frozen
  as `candidate/1.3.0-rc.4`.
- **Its binaries.** They carry `SHA256SUMS` and build records. They come from
  the CI artifact `release-candidate-0ed3df1…`, with a local copy in
  `~/intelligenceos/candidates/1.3.0-rc.4-0ed3df1/`.
- **What rc.4 changed.** The changes since rc.3 are ComputeMesh's response to
  ADR-0053's D-1 and D-2:
  - `restarts` now adds `losses` to `attempts`;
  - a service replica's start is persisted at dispatch;
  - a restored running replica counts a loss.
- **CM13-04, the defect found next.** A replica starts before its `running`
  row commits. If the coordinator gets SIGKILL in that window and restarts,
  there are two replica starts and `restarts` is 0.
- **The proposed fix.** Draft ComputeMesh #18, branch `fix/cm13-04`, not a
  candidate. It states a contract in
  `docs/design/cm13-04-service-start-durability.md`. This ADR treats that
  document as the implementer's claim to test, not as Chronos's oracle.

## Decision

### 1. F1: the rc.4 pin (done)

- **The pin.** `computemesh-1.3.0-rc.4`, source
  `computemesh@0ed3df1a42be0f71a21c2c16446e9127dac5c575 (1.3.0-rc.4)`, as
  `computemesh::V1_3_0_RC4`.
- **Older pins stay as they are.** `computemesh-1.2.1` and
  `computemesh-1.3.0-rc.3` are unchanged. The test
  `every_computemesh_pin_is_kept_and_distinct` fixes all three names and
  sources. Every committed prediction and observation, including EXP-0049 to
  EXP-0051, stays byte for byte.
- **The batch reading of `101532e..0ed3df1`.** The files the model cites
  changed as follows; `hub.rs`, `worker.rs` and `storage.rs` did not change.

  | File | Change | Batch behaviour |
  |---|---|---|
  | `coordinator.rs` | `dispatch` collects a `task_op` for each assignment whose job is a service, and sends them to the persister after shipping every assignment. `State` holds a `Persister`. | Unchanged. A batch assignment adds no op, and the op list sent is empty. |
  | `persist.rs` | `task_op` stores a running task as pending only when `job.spec.service.is_none()`. `Persister` is `Clone`. | Unchanged. |
  | `scheduler.rs` | `restarts` adds `losses`; a restored `Running` row of a service gets `losses + 1`. | Unchanged. The batch path is the same, and ComputeMesh's own test pins it. |

  So the pin shares the batch rules with no parameter.
  `the_rc4_pin_predicts_every_batch_scenario_as_1_2_1_does` predicts the seven
  batch scenarios from the committed files in `rust/differential/rc4/`. It
  checks that each file is the 1.2.1 file with only its model changed, and that
  the predictions are the same bytes once the pin is put back.
  `an_rc4_prediction_refuses_an_observation_of_another_revision` covers
  ADR-0052 §2.

### 2. The service contract, read independently

The contract comes from what rc.4 itself tells its users: `docs/services.md`
and `docs/json-output.md` at `0ed3df1`. Neither the implementation nor the fix
proposal is the source.

- `services.md`: *RESTARTS* "shows the total: every exit, every lost worker and
  every coordinator restart while a replica ran".
- `json-output.md`: `restarts` "counts every exit of a replica, every lost
  worker, and every coordinator restart while a replica ran".

Each replica start after the first is caused by exactly one of those three
events: its process exited, its worker was lost, or the coordinator restarted
while it ran. Nothing else starts a replica again. A replica that never ran
was not running when anything happened to it. So:

- **s3-restart-accounting.** For every replica slot, at any quiescent point,
  `restarts(slot) = starts(slot) − 1` once the slot has started. In the service
  total: `restarts = Σ starts − (replicas that ever started)`. This is an
  **equality**. An undercount and an overcount both break it.
- **s9-no-unrecorded-start.** No replica process runs that the coordinator,
  after any sequence of crashes and recoveries, does not account for, either as
  the current start or as a counted restart. This is s3 seen from the process
  table. It is listed apart because the harness sees it directly: a start
  marker that no `restarts` count matches.

What Chronos predicts for the CM13-04 schedule (one replica; coordinator
SIGKILL after the replica starts and before its row commits; restart on the
same state directory):

| Quantity | Contract (s3) | Reading of rc.4's source |
|---|---|---|
| Replica starts | 2 | 2 |
| `restarts` | 1 | 0: the row is lost uncommitted, so the restore finds no `running` row and counts nothing |
| s3 | holds | **fails** |

So for the rc.4 pin, s3 is predicted to **fail** on this schedule: the rc.4
model predicts the contract violation. The property stays the contract. If the
real rc.4 also fails it, the verdict is `reproduced` and the triage kind is 4,
a real defect. Chronos does not loosen s3 to `restarts ≥ starts − 2`, or to
anything else that rc.4 happens to meet.

### 3. The implementer's claim in #18, against the contract

The design note for #18 promises two things:

1. `restarts ≥ starts − 1` always.
2. `restarts` may overcount by one when the coordinator crashes, or the worker
   is lost, after the start record commits and before `Assign` reaches the
   worker.

Against s3:

- **The undercount.** Claim 1 closes CM13-04's undercount. A model of #18's
  ordering, commit before `Assign`, predicts s3 holds on the CM13-04 schedule.
- **The overcount.** Claim 2 breaks s3 as rc.4's docs state it. In that window
  no replica ran, so rc.4's own words, "while a replica ran", count nothing.
  Under #18, `restarts` would then exceed `starts − 1` by one. Chronos predicts
  this for a schedule with a coordinator crash between the commit and the
  `Assign`. A worker loss in the same window counts it the same way.
- **The decision is the owner's.** Either the documentation changes to
  "committed dispatches after the first", as #18's note says, or the
  implementation keeps the equality. Chronos records the gap as a kind-5
  divergence (code against docs, ADR-0053 §3) to be resolved by that decision.
  It does not adopt either side as its oracle on its own.
- **#18 gets no pin.** It is not a candidate, so this is a reading, not a
  prediction. If a successor candidate carries the fix, it gets its own pin
  (F1's procedure), and s3 is tested as the documentation of that candidate
  states it.
- **The owner's decision (2026-12-20): "Keep the bound."** From 1.3.0-rc.5
  onward (`rc/1.3` at `7dfe920`, not frozen yet), ComputeMesh documents
  `restarts` as committed starts of a replica after its first. Its docs are
  `failure-semantics.md` ("Service replica starts and restarts"),
  `json-output.md`, `services.md` and the CM13-04 design note. Per replica the
  documented contract is:
  - `restarts ≥ starts − 1` always;
  - `restarts ≤ starts − 1 + k`, where `k` counts the coordinator crashes and
    worker losses that fell between a start record committing and the worker
    spawning the process.

  What follows for Chronos:
  - **rc.4 keeps the equality.** Its oracle is unchanged, because the
    equality is what rc.4's documentation says. CM13-04 remains a real rc.4
    defect, triage kind 4.
  - **rc.5 gets the bound.** A model of rc.5, once it is frozen and pinned by
    F1's procedure, checks the bound as `s3b-restart-bound` and never uses the
    equality. `k` is counted from the trace (start-record commits and
    crashes or losses before the worker's `TaskStarted`), never from the
    coordinator's counters.
  - **Nothing earlier changes.** No earlier pin, prediction or observation is
    altered.
  - **The kind-5 gap is closed.** For rc.5 the documentation now states the
    overcount, so it is no longer a divergence there. For rc.4 the
    overcount question never arises, because rc.4 has no commit-before-spawn
    ordering.

### 4. The areas, in the review's order

| Area | Scenarios (`rust/differential/rc4/` and §5) | Model | Real side |
|---|---|---|---|
| Cancellation | `cancel-running`, `cancel-then-worker-kill` | Ready (F1) | Harness (F3) |
| Worker loss | `worker-kill`, `worker-stop`, `worker-loss-bound` | Ready (F1) | Harness (F3) |
| Fencing (stale leases) | `stale-partition` | Ready (F1); i4 `not_observable` through `cli/v1` (ADR-0053 §4.3) | Harness (F3) |
| Service recovery | `service-replica-exit`, `service-worker-kill`, `service-coordinator-kill-before-commit` (CM13-04), `service-coordinator-kill-after-commit` | Needs F2 | Harness (F3) |
| Artifact publication | `publish-restart` | Ready (F1) | Harness (F3) |

### 5. F2: services in the rc.4 model

F2 is the part of ADR-0053's E4 that CM13-04 needs. The rest of E4 (health
states, endpoints, s1, s2 and s4 to s8) follows later.

- **Workload.** `{"at": T, "service": {"replicas": R}}`. A replica runs until it
  is killed.
- **A new fault.** `{"at": T, "exit": {"job": J, "slot": S}}`: the replica's
  process exits (for the harness, `kill -9` of that process).
- **The scheduler, read from rc.4.**
  - A replica that exits goes to pending after the restart backoff (1 s doubling
    to `--max-backoff`; `crash_streak` resets after a 60 s run) and counts one
    `attempt`.
  - A lost worker counts one `loss` and never fails the slot.
  - `restarts = Σ (attempts + losses)`.
- **The coordinator, read from rc.4.**
  - `dispatch` ships `Assign` and only then enqueues the replica's `running`
    row on the persister's normal commit timer. A crash before the commit
    loses the row, which is the model's existing rule for uncommitted batches.
  - A restore of a `running` row counts a loss.
- **The checker.** `s3-restart-accounting` compares `restarts` with replica
  starts. The starts come from the trace (`Started` notes at the worker), never
  from the coordinator's counters, so the oracle does not read the thing it
  checks.
- **Pins.** Services exist only under the rc.4 pin. A service workload under
  `computemesh-1.2.1` or `computemesh-1.3.0-rc.3` is refused. rc.3's rule
  (`restarts = Σ attempts`) is not modelled, because rc.3 is superseded and
  its D-1 was observed directly.
- **Validation.**
  - `service-coordinator-kill-before-commit` predicts s3 fails, with 2 starts
    and 0 restarts.
  - `service-coordinator-kill-after-commit` predicts s3 holds, with 2 starts
    and 1 restart.
  - `service-replica-exit` and `service-worker-kill` predict s3 holds.
  - A mutated checker that reads the coordinator's counter for starts is shown
    to miss CM13-04.

**F2 results (done).** Each scenario was predicted over 20 seeds, and all 20
runs agree:

| Scenario (`rust/differential/rc4/`) | Outcome | Replica starts | `restarts` | s3 | Also |
|---|---|---|---|---|---|
| `service-coordinator-kill-before-commit` (CM13-04) | `1:R` | 2 | 0 | **fails** | — |
| `service-coordinator-kill-after-commit` (control) | `1:R` | 2 | 1 | holds | — |
| `service-replica-exit` (2 replicas, slot 0 exits twice) | `1:RR` | 4 | 2 | holds | i3, i6 hold |
| `service-worker-kill` | `1:R` | 2 | 1 | holds | h4 fails: the killed worker's replica keeps running (338 ticks of overlap), which rc.4's `services.md` now documents |

- **The commit window.** The model holds the coordinator's commit for 5 s
  (`"commit": 20`) in the two coordinator-kill scenarios. This stands in for
  the real harness holding SQLite's write lock. The crash at tick 35 lands
  after the replica starts and before its row commits; the crash at tick 80
  lands after the commit.
- **Mutation check.** With the rc.4 rule that counts a restored running
  replica removed (rc.3's behaviour), the after-commit control fails s3 in
  every run. The check sees the difference.
- **Tests:**
  - `rc4_service_scenarios_predict_the_documented_restart_contract` fixes the
    table above;
  - `services_are_refused_under_earlier_pins`;
  - `rc4_service_replicas_restart_and_count_every_restart` covers the
    scheduler rules.
- **Batch outputs are unchanged.** A batch trace prints nothing new, the 82
  parity tests pass, and every committed prediction stays byte for byte.
- **Simplifications:**
  - The replica's run time for `crash_streak` is measured at the coordinator,
    from assignment to result.
  - Health states, endpoints and `--max-backoff` are not modelled; the default
    of 300 s is used.

### 6. F3: the harness, a separate draft pull request

- **Where it lives.** A new ComputeMesh branch,
  `claude/differential-harness-1.3.0-rc.4`, cut from `candidate/1.3.0-rc.4`
  without touching that ref. It is a draft pull request of its own; #16 (1.2.1)
  stays as it is.
- **What it drives.** The checksummed rc.4 binary, from outside: `cli/v1` JSON,
  `wait` exit codes, a copy of the state directory, the process table, and
  start markers written by task and replica commands. Nothing is compiled from
  the candidate.
- **Every run is kept.** One `chronos-observation/1` per run. Each run's
  bundle is kept whatever it found: observation, logs, copied state and
  commands. That includes successful runs, failed runs and inconclusive runs,
  where the fault missed its window. An inconclusive run is labelled, never
  dropped. A proposal card for this work was raised with the user.

### 6a. F5 and F6: the comparison and its triage (done)

The harness is ComputeMesh draft PR #19, revisions `eb3e33c`, `9a67030` and
`e4a47e7`. It ran the checksummed rc.4 binary for macOS arm64 (binary SHA-256
`f904abb1…14b9c9`, revision `0ed3df1`). All 11 scenario SHA-256s match
`rust/differential/rc4/` at `5e05a11`. Each scenario was predicted over 20
seeds and compared with `chronos compare`.

The compare reports are not in the repository. They are kept with the
observation bundles, in
`~/intelligenceos/differential-observations/1.3.0-rc.4/_chronos-compare-f5eb426/`.

| Scenario | Observed runs | agree | reproduced | discrepancy |
|---|---|---|---|---|
| `cancel-running` | 2 | 20 | 0 | 0 |
| `cancel-then-worker-kill` | 2 | 18 | 0 | **4** |
| `publish-restart` | 3 | 36 | 0 | 0 |
| `service-coordinator-kill-after-commit` | 3 | 21 | 0 | 0 |
| `service-coordinator-kill-before-commit` | 3 | 18 | **3 (s3)** | 0 |
| `service-replica-exit` | 3 | 18 | 0 | 0 |
| `service-worker-kill` | 3 | 18 | 3 (h4) | 0 |
| `stale-partition` | 1 | 11 | 0 | 0 |
| `worker-kill` | 2 | 22 | 2 (h4) | 0 |
| `worker-loss-bound` | 2 | 16 | 2 (h4) | **1** |
| `worker-stop` | 2 | 22 | 0 | 0 |

**Triage, by ADR-0052 §7's four kinds.**

1. **CM13-04 is reproduced.** `s3-restart-accounting` fails in 3 of 3 real
   runs, as predicted: 2 replica starts and `restarts` 0, where rc.4's
   documentation requires 1.
   - Kind 4: a defect of rc.4 against its own documented contract.
   - ADR-0052 §7 asks for a failing ComputeMesh regression test that
     reproduces it without Chronos. `scripts/repro-cm13-04.sh` on
     `fix/cm13-04` reproduces it, and the owner's fix is #18. Whether that
     script stands as the regression contract, or a test is added in #18, is
     for the ComputeMesh session to settle. Chronos proposes nothing to
     ComputeMesh here.
   - The after-commit control agrees: 1 restart.
   - The oracle is the equality rc.4 documents. It was not changed.
2. **Orphans are reproduced.** `h4-no-orphans` fails as predicted in
   `worker-kill`, `worker-loss-bound` and `service-worker-kill`. This
   behaviour is documented in 1.2.1 and in rc.4, so it is no new finding.
3. **`cancel-then-worker-kill` is a discrepancy of the scenario's timing, not
   of ComputeMesh.**
   - The four discrepancies are h4 and `orphaned_runs`, two in each run.
   - **In the model,** the Abort messages are in flight when n3 crashes at
     tick 61: 1 tick of latency means they arrive after the crash, so n3's
     two tasks are orphaned.
   - **In the real runs,** every task process had already ended before the
     kill (`task_processes_alive: 0` at the kill). The harness's kill follows
     `cmesh cancel`'s return, and the Aborts went out before that return over
     localhost.
   - So the window the scenario aims at, a worker lost with an Abort
     undelivered, was not hit in the real runs. Nothing in the real runs
     contradicts the documented contract, and i7 agrees.
   - Kind 2, harness error: the harness cannot place the kill while an Abort
     is undelivered, so it did not realize the scenario's fault. Nothing about
     ComputeMesh is claimed.
   - The prediction and the model are kept. Realizing that window needs the
     harness to stall n3's link before the cancel and to kill n3 while it is
     stalled. That is a harness feature, recorded as a follow-up; until it
     exists these runs say nothing about the window.
4. **`worker-loss-bound` run 1's i3 failure is a harness defect.**
   - The run was made by harness `eb3e33c`. Its i3 proxy judged a task that
     the 5th lost worker failed, a task with no stored result.
   - `9a67030` fixed the proxy: such a task does not exercise i3. Run 2, made
     by `9a67030`, reports i3 as not exercised, as predicted.
   - Kind 2, harness error, already fixed. Nothing about ComputeMesh is
     claimed, and run 1 is kept as it was.

**Status.**

- **Kind-4 findings: one.** CM13-04. It is fixed by ComputeMesh #18 for
  rc.5 onward.
- **Owner questions raised by the comparison: none.**
- **Not covered here:**
  - E3, the exit-code property (F4, since done in §6b). The harness checked by its own means that
    `cmesh wait --json` exits as `json-output.md` says, but that is not a
    Chronos verdict.
  - Linux runs.
  - rc.5, which is not frozen.

### 6b. F4: ADR-0053's E3, the exit code and `not_modelled` (done)

**`exit-code` and `wait_exit_code`.**

- For the 1.3 pins only (rc.3 and rc.4), every model run adds:
  - the invariant `exit-code`;
  - the measurement `wait_exit_code`.
- Both are derived from the predicted outcome, as `json-output.md` assigns
  `cmesh wait --json`'s exit code: 0 for `succeeded`, 2 for `failed` or
  `cancelled`.
- They are exercised only when the run has exactly one job, a batch job, and
  every task of it ended. A service has no `wait` code, and an unfinished job
  has none yet.
- 1.2.1 had no documented exit code, so its pin is unchanged. Every committed
  1.2.1 output stays byte for byte.
- The equivalence tests (E1 and F1) set the two additions aside and check them
  separately:
  - `cancel-running`, `cancel-then-worker-kill` and `worker-loss-bound`
    predict 2;
  - the other four batch scenarios predict 0;
  - every rc.4 service scenario leaves `exit-code` not exercised.

**`not_modelled`.**

- An observation may list `harness_only` property ids. These are properties
  the harness checks against ComputeMesh's documentation and no model predicts,
  such as s7.
- Each such property gets the verdict `not_modelled`, never `agree`.
- `compare` refuses:
  - a property declared harness-only that the prediction does predict;
  - an undeclared property the prediction does not know (as before).
- `not_modelled` is counted in a report only when it occurs, so every earlier
  report keeps its bytes.

**Tests.** Hand-written fixtures, labelled as such:

- `e3_exit_code_and_not_modelled_on_fixtures` produces `agree`,
  `discrepancy` (a mutated observation: exit code 0 and `exit-code` failing
  for a cancelled job) and `not_modelled`, and both refusals;
- `the_exit_code_is_derived_from_one_finished_batch_job`;
- `harness_only_is_read_strictly`.

**On the rc.4 observations.** Re-run with F4, the comparison is unchanged
except that `exit-code` is `not_observable` in every batch run. The harness
records `cmesh wait`'s code only under `volatile.wait`, which Chronos never
compares. Reporting it in `runs` (`exit-code` and `wait_exit_code`) is asked
of the harness (PR #19).

**Compared (done).**

- Harness `15f72af` now reports `exit-code` and `wait_exit_code` in every
  batch run. It rebuilt the files from the codes it had recorded, without
  rerunning ComputeMesh, and kept the previous files as `observation.v1.json`.
- The comparison was run with Chronos `2b9afec`. All 14 batch runs agree on
  both:
  - exit 2 for the cancelled jobs (`cancel-running`,
    `cancel-then-worker-kill`) and for the failed job (`worker-loss-bound`);
  - exit 0 for `publish-restart`, `stale-partition`, `worker-kill` and
    `worker-stop`.
- The service runs report no exit code. For them `exit-code` is predicted not
  exercised, and its verdict is `not_observable`.
- No `harness_only` property was declared, so no `not_modelled` verdict
  occurs.
- Every other verdict is as §6a records.
- The reports are kept outside the repository, in
  `~/intelligenceos/differential-observations/1.3.0-rc.4/_chronos-compare-2b9afec/`.

### 7. Milestones

| | What | Where | Needs |
|---|---|---|---|
| **F1** | The rc.4 pin, the batch reading, the rc.4 batch scenarios, the pin tests | Chronos (done) | — |
| **F2** | Services in the rc.4 model, as in §5 | Chronos (done) | F1 |
| **F3** | The rc.4 harness, as in §6 | ComputeMesh, a new draft pull request | the user starting it |
| **F4** | ADR-0053's E3: `exit-code` and `not_modelled` | Chronos (done) | F1 |
| **F5** | The campaign: 10 runs a scenario on macOS; Linux when a Linux host is available (Docker is unusable here) | both | F2, F3, F4 |
| **F6** | Triage by ADR-0052 §7 and ADR-0053 kind 5. CM13-04 is expected `reproduced`, kind 4. #18's overcount is recorded as kind 5, pending the owner's decision. | Chronos | F5 |

## Consequences

- **No existing output changes.** There are three pins now. Later
  candidates each add one by the same procedure.
- **CM13-04 against Chronos's oracle.** It is predicted by the rc.4 model and
  judged against the documented contract, so its verdict cannot become `agree`
  by loosening the property.
- **A decision for the owner.** #18 swaps an undercount for a bounded overcount.
  The owner must choose between changing the documentation and tightening the
  fix. Chronos's s3 follows the candidate's own documentation, whichever is
  chosen.

## Questions for the owner

1. ~~**Which count is intended?**~~ Answered 2026-12-20: "Keep the bound", from
   rc.5 on; rc.4 keeps the equality it documents (§3).
2. **Where should Linux runs come from** for F5: a cloud session, CI, or a host
   you name?
3. **ADR-0053's Q2 to Q5 carry over.** Q1 is answered by the review: a
   separate draft harness per candidate.

## Relationships

- **Supersedes, for rc.4,** the comparison plan of
  [ADR-0053](0053-computemesh-1.3-differential-campaign.md). ADR-0053's pin and
  evidence stay.
- **Extends** [ADR-0052](0052-computemesh-real-system-differential.md): §2 pins
  and §7 triage.
- **Builds on** [ADR-0047](0047-computemesh-model.md).

---
title: "ADR-0061 — A model of ComputeMesh 1.3.0-rc.5 and the owner's restart bound"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-22
tags: [chronos]
---

# ADR-0061 — A model of ComputeMesh 1.3.0-rc.5 and the owner's restart bound

**Status: accepted** by the owner on 2026-12-22, for the model only, through
[ADR-0063](0063-one-computemesh-services-model.md) (question 4): it is the record of what was
built. It was numbered ADR-0055 on `proposed/computemesh-1.3.0-rc.5-differential`; scenario
files under `rust/differential/rc4/` to `rc9/` still use that number, because predictions record
their hashes. Its results were re-checked in
[EXP-0062](../06-experiments/EXP-0062-computemesh-rc4-rc7-independent-check.md) (predictions and
differentials reproduced byte for byte; no new real runs). The model has not had an
independent review.

**As proposed.** The work is on the branch
`proposed/computemesh-1.3.0-rc.5-differential`, stacked on ADR-0060's branch, and
on its draft pull request.

This ADR authorizes none of the following:
- a merge;
- a push to any ComputeMesh branch, tag or `candidate/*` ref;
- a change to IntelligenceOS, CodeProof acceptance pins, Alpha 001, Noetform
  Assurance, or the pinned Sandbox integration;
- a change to the rc.4 harness (ComputeMesh #19) or a new harness session.

## Context

ComputeMesh 1.3.0-rc.5 is frozen as `candidate/1.3.0-rc.5` at
`7dfe920a9c07eb8a6747f9e0a356aeb78317a27b`. It differs from rc.4 (`0ed3df1`) in three
commits:

- `7e1d1b7`: the CM13-04 fix (#18);
- `e7f6d2e`: the version bump;
- `7dfe920`: documentation of the `restarts` bound.

The owner decided "Keep the bound" (ADR-0060 §3):

- **From rc.5 onward** a service's `restarts` satisfies
  `starts − 1 ≤ restarts ≤ starts − 1 + k` for each replica. Here k counts the
  coordinator crashes and worker losses that fall between a start record
  committing and the worker spawning the process.
- **rc.4** keeps the equality `restarts = starts − 1`. It stays the rc.4 oracle, so
  CM13-04 stays a real rc.4 defect.

As with rc.4, Chronos predicts the intended contract on its own. Its sources are:
- the owner's decision;
- rc.5's own documentation: `failure-semantics.md` ("Service replica starts and
  restarts"), `json-output.md` (`restarts`) and `services.md`.

The design note `docs/design/cm13-04-service-start-durability.md` is the
implementer's claim. It is not the oracle.

## Decision

### 1. The rc.5 pin

`V1_3_0_RC5` is a new pin:

- **Name:** `computemesh-1.3.0-rc.5`.
- **Source:** `computemesh@7dfe920a9c07eb8a6747f9e0a356aeb78317a27b (1.3.0-rc.5)`.

It is the fourth entry of `PINS` and of the scenario file's `MODELS`. The earlier pins
are not edited. Services are accepted under rc.4 and rc.5 only.

### 2. The rc.5 dispatch rule, read from the source

These rules come from `git diff 0ed3df1 7dfe920 -- src/coordinator.rs
src/scheduler.rs`. They do not come from the design note.

- **The start record is persisted first.** A service replica's `running` row is
  persisted, and its `Assign` is held until that batch commits (`HeldDispatch`,
  `held_dispatches`). Batch tasks are sent at once, as before.
- **After a successful commit,** the `Assign` is sent only if the lease is still
  the one running on that worker (`running_lease`). The model records this as the
  note `AssignSent`.
- **Otherwise the dispatch is undone** (`Scheduler::unstarted`). The model records
  this as the note `Unstarted`, which frees the slot like an outcome. There are
  three cases:
  - The service was stopped meanwhile: the slot is released, persisted, and
    dispatch runs again.
  - The commit failed and the replica is still running: it returns to pending and
    is retried after `UNSTARTED_RETRY` (1 s = 4 ticks). No counter changes.
  - Anything else is stale and changes nothing.

The rc.4 pin keeps its dispatch exactly: `Assign` first, then the row.
`CoordinatorNode::new` takes a `held_starts` flag, which only the rc.5 pin sets.

### 3. `s3b-restart-bound`, the rc.5 oracle

The check `s3b-restart-bound` (kind invariant) replaces `s3-restart-accounting`
for the rc.5 pin only. For each service it checks, at a quiescent end:

`starts − replicas ≤ restarts ≤ starts − replicas + k`

The parts of the check come from these sources:

| Part | Source |
|---|---|
| `starts` | the workers' `TaskStarted` notes |
| `restarts` | the coordinator's last `Restarts` view, as the CLI would show it |
| `k` | the leases with an `AssignSent` note but no `TaskStarted`: committed dispatches that never started |

Every term comes from the trace, and none from the coordinator's counters. The
measurement `unstarted_dispatches` reports k.

The check is attached whenever the scenario starts a service. In a run whose service
submit failed, it is therefore `not_exercised` rather than missing.

### 4. Scenarios, in `rust/differential/rc5/`

- **The 11 rc.4 files with the model name changed.** That is 7 batch scenarios and
  4 service scenarios. A test keeps each batch file equal to its 1.2.1 file except
  for the model.
- **Four new scenarios:**
  - `service-worker-kill-before-start`: the start record commits, the `Assign` is
    sent, and the worker is killed before the replica starts. This is the upper
    side of the bound, k = 1.
  - `service-coordinator-kill-before-start`: the coordinator-side twin, asked for
    by the rc.5 harness. The start record commits and the `Assign` is sent, but
    it is held on the way (a partition in the model, a relay in the harness).
    The coordinator is killed and restarted, and the restored running row counts
    a restart for a replica that never ran (k = 1).
  - `service-worker-kill-while-committing`: the worker is killed while the start
    record is still in a 5 s commit window.
  - `service-commit-fails`: 3 in 10 commit batches fail, so start records are
    retried.

### 5. Predictions (20 seeds each)

| Scenario | Starts | `restarts` | k | `s3b` |
|---|---|---|---|---|
| coordinator kill before commit (CM13-04) | 1 | 0 | 0 | holds: the fix works |
| coordinator kill after commit | 2 | 1 | 0 | holds |
| replica exit ×2 | 4 | 2 | 0 | holds |
| worker kill | 2 | 1 | 0 | holds (h4 still fails: orphans) |
| worker kill after commit, before start | 1 | 1 | 1 | holds: the allowed overcount |
| coordinator kill after commit, before start | 1 | 1 | 1 | holds: the allowed overcount |
| **worker kill while committing** | 1 | 1 | 0 | **fails** |
| failed start-record commits | 0–4 | 0–2 | 0 | holds (16 runs; 4 lost the submit) |

All 7 batch scenarios predict exactly as under 1.2.1. The E3 additions are the
exception: the `exit-code` property and the `wait_exit_code` measurement.

**Candidate finding, from the model and not yet observed: a restart counted for a
worker lost before the commit.**

- In rc.5, `Scheduler::remove_worker` counts a loss for every `Running` task the
  lost worker holds. That includes a replica whose start record is still being
  committed and whose `Assign` was never sent.
- So when the worker is lost before the commit, `restarts` counts a start that
  never happened. That loss is outside k, which covers only the interval from the
  commit to the spawn.
- The contract the owner and rc.5's documentation state therefore predicts a
  violation. This is ADR-0052 kind 4, a real defect or documentation gap, pending
  a real run.
- The ComputeMesh session will check it in the source and take it to the owner.
  Chronos does not widen k to fit it.

### 6. Tests

- The rc.5 batch scenarios predict as 1.2.1 does.
- The rc.5 service table in §5 holds, including determinism and verified evidence.
- `rc5_unstarted_dispatches_count_nothing` tests the scheduler.
- **Mutation tests** show that `s3b` catches real errors in both directions:
  - rc.4's dispatch judged under rc.5's contract breaks the lower side on CM13-04.
  - rc.4's equality judged against rc.5's dispatch rejects the documented
    overcount.
- **Unchanged:** the rc.4 service test still predicts `s3` failing on CM13-04, and
  the earlier pins are unchanged.

Results: 645 unit tests and 82 parity tests pass; `cargo fmt --check` and clippy
`-D warnings` are clean.

### 7. Real runs

Comparing against real rc.5 runs needs a harness change from rc.4:
- the rc.5 binaries;
- the new scenarios, especially stalling a start record's commit while a worker
  is killed;
- `s3b` and `unstarted_dispatches` in `runs[]`.

That waits for the owner. This ADR starts no harness session and does not change #19.

### 8. Compared against real rc.5 runs (done, macOS)

**The runs.** The rc.5 harness is ComputeMesh draft PR #21, made by another session.
- It made 44 runs over 15 scenarios on macOS arm64.
- Every run used the `7dfe920` binary, checked against `SHA256SUMS` before each run.
- The bundles are in `~/intelligenceos/differential-observations/1.3.0-rc.5/`.

**The comparison.** Chronos predicted every scenario at `606b8cb` (20 seeds each)
and compared it with each run's `observation.json`. The reports are in
`_chronos-compare-606b8cb/` beside the bundles. Not compared:
- `_smoke*` and `_bin`;
- `service-replica-exit` run 1: a harness bug, logs only, no observation.

**Totals:** 380 agree, 9 reproduced, 4 discrepancies, 515 not observable and
71 not exercised.

| Area | Result |
|---|---|
| Batch scenarios, 15 runs | All agree except `cancel-then-worker-kill`, whose 4 discrepancies (h4 and `orphaned_runs`, 2 runs) are the same as on rc.4. They are kind 2, a harness error: the kill lands after the Aborts are delivered (ADR-0060 §6a). |
| `exit-code`, `wait_exit_code` | Agree in every batch run. |
| Service scenarios, 28 runs | `s3b-restart-bound`, `replica_starts`, `service_restarts` and `unstarted_dispatches` all agree. |
| CM13-04 (`service-coordinator-kill-before-commit`) | 3/3 agree: 1 start, 0 restarts. The fix holds on the real binary. |
| The allowed overcount (`service-worker-kill-before-start`, `service-coordinator-kill-before-start`) | 3/3 and 5/5 agree, with k = 1. |
| **`service-worker-kill-while-committing`** | **s3b reproduced 3/3:** 1 start, `restarts` 1, k 0. |
| `h4-no-orphans` | Reproduced, as on rc.4. Lost workers' processes remain: `service-worker-kill`, `worker-kill`, `worker-loss-bound`. |

**Triage (ADR-0052 §7).** The worker-kill-while-committing violation is now
observed, not only modelled. It is kind 4: a defect, or a gap in the
documentation, for the owner to decide (Question 1).

**`service-commit-fails`.** All 6 runs agree, but they need care:
- **Runs 4–6** injected real commit failures. The harness held SQLite's write lock
  for 12 s.
- **Runs 1–3 are inconclusive.** They held the lock for 8 s. The persister retries a
  batch alone after a failed group commit, with a second 5 s busy wait, so no start
  record failed.

The model's `batch_fail` abstracts the time a lock must be held, so it needs no
change. The retry is recorded here for a later model that times commits.

**Not done:** Linux runs, because no host was available.

## Consequences

- **No earlier output changes.** The rc.4 model, its predictions and every
  observation bundle stay as they are.
- **The two pins keep their own oracles.** CM13-04 fails the rc.4 oracle and holds
  under the rc.5 oracle, because each pin is judged by its own documentation and
  the owner's decision.

## Questions for the owner

1. **A worker lost while a start record commits.** Is that loss meant to count?
   - If yes, the bound's k should also count worker losses before the commit, and
     the documentation should say so.
   - If no, `remove_worker` should not count a loss for a held, unsent replica.
2. **Go-ahead for an rc.5 harness.** Should it be a new draft PR, or a change to
   #19?

## Relationships

- **Followed by** [ADR-0056](0056-computemesh-1.3.0-rc.6-model.md): the owner
  answered Question 1 with the CM13-05 fix, rc.6, modelled there. This ADR's
  rc.5 pin and evidence stay.
- **Follows** [ADR-0060](0060-computemesh-1.3.0-rc.4-differential-campaign.md)
  §3, the owner's decision. Its rc.4 pin and evidence stay.
- **Extends** [ADR-0052](0052-computemesh-real-system-differential.md): §2 pins
  and §7 triage.

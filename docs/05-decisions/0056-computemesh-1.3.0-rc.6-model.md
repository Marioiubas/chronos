---
title: "ADR-0056 — A model of ComputeMesh 1.3.0-rc.6 (the CM13-05 fix)"
type: adr
status: open
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0056 — A model of ComputeMesh 1.3.0-rc.6 (the CM13-05 fix)

**Status: proposed.** The work is new commits on the branch
`proposed/computemesh-1.3.0-rc.5-differential` (ADR-0055's branch, draft pull
request #4). It authorizes nothing that ADR-0055 does not: no merge, no
ComputeMesh branch, tag, `candidate/*` ref or pull request touched, no harness
session.

## Context

ADR-0055 §8 reproduced the model's candidate finding 3/3 on real rc.5 runs: a
worker lost while a service replica's start record is still committing counts a
restart for a replica never sent to it, so `s3b-restart-bound` fails. The owner
named it CM13-05 and authorized 1.3.0-rc.6 = rc.5 + the fix (ComputeMesh #20,
merged into `rc/1.3`).

rc.6 is `42901c7c275d30d34e5b31d89d4743f7bba48321` on `rc/1.3`. It is **not yet
frozen** as a `candidate/*` ref (its CI is being rerun after an unrelated macOS
test flake). If the frozen commit differs, the pin's source must be re-read and
the pin added again under the frozen commit; this one is never edited.

## Decision

### 1. The pin

`V1_3_0_RC6`: name `computemesh-1.3.0-rc.6`, source
`computemesh@42901c7c275d30d34e5b31d89d4743f7bba48321 (1.3.0-rc.6)`. It is the
fifth entry of `PINS` and the sixth of the scenario file's `MODELS`. Services
are modelled for rc.4, rc.5 and rc.6.

### 2. The rule, read from the source

From `git diff 7dfe920 42901c7 -- src/scheduler.rs src/coordinator.rs` (the
other changed files are the version, CHANGELOG, docs and a test):

- `InFlight` gains `unsent`, set at placement for a service replica
  (`unsent: job.spec.service.is_some()`).
- `held_dispatches` calls `Scheduler::mark_sent(worker, lease)` just before
  `send_assign`, only when the commit succeeded and the lease is still running
  there. `mark_sent` clears `unsent` for that lease and touches nothing else.
- `remove_worker` adds `losses += 1` for a lost `Running` task only if it is not
  `unsent`. The replica is still requeued as before.

Nothing else in the dispatch changes: the `Assign` is held as in rc.5, a failed
commit retries after 1 s, a stopped service's held slot is released.

**In the model.** `Scheduler` keeps the unsent leases in a set (leases are
unique, so a lease stands for rc.6's `(worker, lease)`), filled only after
`track_unsent()`. The coordinator calls `track_unsent()` on its new scheduler
when its `unsent_no_loss` flag is set, which only the rc.6 pin sets, and calls
`mark_sent` in `send_assign`; under every earlier pin nothing is tracked, so
`mark_sent` and the check in `remove_worker` change nothing. `run_as` takes
`unsent_no_loss` beside `held_starts`, so the mutation tests can mix them.

### 3. The oracle

Unchanged: `s3b-restart-bound`, `starts − 1 ≤ restarts ≤ starts − 1 + k`, with k
the leases that have an `AssignSent` note and no `TaskStarted`. rc.6's
`failure-semantics.md` narrows the overcount's wording to "a coordinator crash
between the commit and the start, or a lost worker that had already been sent
the assignment", which is exactly what k already counts: a worker lost before
the send never had an `AssignSent`. So the check, its text and its measurement
`unstarted_dispatches` are kept byte for byte, and rc.5's evidence is not
disturbed.

### 4. Scenarios: `rust/differential/rc6/`

The 15 files of `rc5/` with only the model changed (a test keeps them so). rc.6
is therefore predicted on exactly the scenarios rc.5 was compared on.

### 5. Predictions (20 seeds each)

| Scenario | rc.5 | rc.6 |
|---|---|---|
| 7 batch scenarios | as 1.2.1 | as 1.2.1 (same bytes but for the pin) |
| coordinator kill before commit (CM13-04) | 1 start, restarts 0, k 0, s3b holds | same |
| coordinator kill after commit | 2, 1, 0, holds | same |
| replica exit ×2 | 4, 2, 0, holds | same |
| worker kill | 2, 1, 0, holds (h4 fails: orphans) | same |
| worker kill after commit, before start | 1, 1, 1, holds | same |
| coordinator kill after commit, before start | 1, 1, 1, holds | same |
| **worker kill while committing** | 1, **restarts 1**, 0, **s3b fails** | 1, **restarts 0**, 0, **s3b holds** |
| failed start-record commits | 0–4, 0–2, 0, holds | same |

Every rc.6 prediction file was diffed against its rc.5 file after normalizing
the pin name, source and scenario hash: the only difference is the
worker-kill-while-committing `s3b` verdict (20 fail → 20 hold) and its
`service_restarts` (1 → 0). **No other difference**, so nothing unexpected to
report.

### 6. Earlier pins unchanged

- The rc.5 predictions of all 15 scenarios are byte-identical to the ones made
  at `606b8cb` for ADR-0055 §8's comparison (in
  `differential-observations/1.3.0-rc.5/_chronos-compare-606b8cb/`).
- The rc.4 predictions of all 11 scenarios are byte-identical to the ones in
  `differential-observations/1.3.0-rc.4/_chronos-compare-2b9afec/`.
- The existing 1.2.1, rc.3, rc.4 and rc.5 tests pass unchanged.

### 7. Tests

- `the_rc6_pin_predicts_every_batch_scenario_as_1_2_1_does`.
- `every_rc6_scenario_is_its_rc5_file_with_the_model_changed`.
- `rc6_service_scenarios_predict_the_bound_holding_after_cm13_05`: the §5 table,
  with determinism and verified evidence. It shares the case table with the rc.5
  test, which differs only in the one row.
- `rc6_a_worker_lost_before_the_assign_is_sent_counts_no_restart`: the scheduler
  (unsent → no loss, sent → loss, untracked → loss, batch → loss).
- **Mutation** `rc6_restart_bound_holds_where_rc5_counting_breaks_it`: on
  `rc6/service-worker-kill-while-committing`, rc.6 holds (1 observation, 0
  violations) and rc.5's counting on the same run breaks `s3b` (1 violation).
  rc.6 still allows the documented overcount, and dropping the held dispatch
  brings CM13-04 back.
- `every_computemesh_pin_is_kept_and_distinct` lists the rc.6 pin.

Results: 650 unit tests and 82 parity tests pass; `cargo fmt --check` and clippy
`-D warnings` are clean.

### 8. Real runs

Not done here. They need the rc.6 binary once frozen (and checksummed) and the
rc.5 harness (ComputeMesh #21) pointed at it. The prediction to test is the one
row that changed: worker kill while committing, `restarts` 0, `s3b` holds; and
every other row agreeing as on rc.5.

## Consequences

- rc.5 stays judged and predicted as before: CM13-05 remains a real rc.5 defect,
  reproduced 3/3.
- rc.6 is predicted to close it with no other change in behaviour the model can
  see.

## Relationships

- **Follows** [ADR-0055](0055-computemesh-1.3.0-rc.5-model.md) §8 and its
  Question 1, answered by the owner with the fix.
- **Extends** [ADR-0052](0052-computemesh-real-system-differential.md) §2 (pins).

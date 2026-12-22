---
title: "ADR-0056 — A model of ComputeMesh 1.3.0-rc.6 (the CM13-05 fix)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-22
tags: [chronos]
---

# ADR-0056 — A model of ComputeMesh 1.3.0-rc.6 (the CM13-05 fix)

**Status: accepted** by the owner on 2026-12-22, for the model only, through
[ADR-0063](0063-one-computemesh-services-model.md) (question 4): it is the record of what was
built. Its results were re-checked in
[EXP-0062](../06-experiments/EXP-0062-computemesh-rc4-rc7-independent-check.md) (predictions and
differentials reproduced byte for byte; no new real runs). The model has not had an
independent review.

**As proposed.** The work is new commits on the branch
`proposed/computemesh-1.3.0-rc.5-differential` (ADR-0061's branch, draft pull
request #4). It authorizes nothing that ADR-0061 does not: no merge, no
ComputeMesh branch, tag, `candidate/*` ref or pull request touched, no harness
session.

## Context

ADR-0061 §8 reproduced the model's candidate finding 3/3 on real rc.5 runs: a
worker lost while a service replica's start record is still committing counts a
restart for a replica never sent to it, so `s3b-restart-bound` fails. The owner
named it CM13-05 and authorized 1.3.0-rc.6 = rc.5 + the fix (ComputeMesh #20,
merged into `rc/1.3`).

rc.6 is frozen as `candidate/1.3.0-rc.6` at
`f5f01e22b87cca1e3b07bdcba2b449b331be98ba` (ComputeMesh's
`evidence/release-candidates/1.3.0-rc.6/PROVENANCE.md`). The model was first
read at `42901c7` on `rc/1.3`, before the freeze; §1a records the re-pin.

## Decision

### 1. The pin

`V1_3_0_RC6`: name `computemesh-1.3.0-rc.6`, source
`computemesh@f5f01e22b87cca1e3b07bdcba2b449b331be98ba (1.3.0-rc.6)`. It is the
fifth entry of `PINS` and the sixth of the scenario file's `MODELS`. Services
are modelled for rc.4, rc.5 and rc.6.

### 1a. The re-pin from `42901c7` to the frozen `f5f01e2`

The pin was first committed (`a346710`) with source `42901c7`, explicitly
provisional because rc.6 was not frozen. rc.6 was then frozen one commit later,
at `f5f01e2` (ComputeMesh #23). Checked with git in the rc worktree:

- `git log 42901c7..f5f01e2` is that one commit, and `42901c7` is its ancestor.
- `git diff 42901c7 f5f01e2` touches only `src/worker.rs`, inside `mod tests`
  (the unit test `workspaces_are_private_and_broker_files_never_outlive_them`
  now shares one `tree` lock).
- `src/scheduler.rs`, `src/coordinator.rs` and `docs/` are byte-identical.

So the reading in §2 holds for `f5f01e2`. The pin's source was **updated in
place**, not added as a second pin, because:
- no prediction stamped `42901c7` was ever published, compared or kept as
  evidence (only in a scratch directory), and the commit is on an unmerged
  draft branch;
- a second pin could not share the name `computemesh-1.3.0-rc.6`, and the real
  harness stamps the frozen revision, which `compare` must match.

The rule "a pin is never edited once a prediction names it" therefore is not
broken. Every rc.6 prediction was rerun after the re-pin. Apart from the
revision string and the provenance that follows from it, they equal the
`42901c7` predictions.

### 2. The rule, read from the source

From `git diff 7dfe920 42901c7 -- src/scheduler.rs src/coordinator.rs`, identical
to `7dfe920..f5f01e2` for these files (the other changed files are the version,
CHANGELOG, docs and tests):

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
  at `606b8cb` for ADR-0061 §8's comparison (in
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

Not done in the first commit. They need the frozen, checksummed rc.6 binary and
the rc.5 harness (ComputeMesh #21) pointed at it; §9 records the comparison. The
prediction to test is the one row that changed: worker kill while committing,
`restarts` 0, `s3b` holds; and every other row agreeing as on rc.5.

### 9. Compared against real rc.6 runs (done, macOS)

**The runs.** An rc.6 harness session made the campaign with
`computemesh tests/differential-rc6 @ a104ecb`.
- It made 39 runs over 15 scenarios on macOS arm64. All succeeded, none was
  inconclusive.
- Every run used the release archive `cmesh-v1.3.0-rc.6-aarch64-apple-darwin.tar.gz`
  (sha256 `5fe91109…e919`; binary `c271b60c…06b4`), checked before each run.
- Each bundle's `system.revision` is `f5f01e2`. Its `scenario.sha256` matches
  `rust/differential/rc6/` at `b056b64`.
- The bundles are in `~/intelligenceos/differential-observations/1.3.0-rc.6/`.
  `_smoke/`, a local non-candidate build, and `_bin/` are not compared.

**The comparison.** Chronos (clean build of `b056b64`) predicted every scenario
(20 seeds) and compared each run's `observation.json`. The reports are in
`_chronos-compare-b056b64/`, beside the bundles; `totals.txt` there has the
per-scenario counts.

**Totals:** 910 verdicts over 39 runs: 362 agree, 6 reproduced, 4 discrepancies,
473 not observable, 65 not exercised.

| Area | Result |
|---|---|
| **`service-worker-kill-while-committing`** (CM13-05) | **3/3 agree:** 1 start, `service_restarts` 0, k 0, `s3b` holds. On rc.5 the same scenario reproduced the violation 3/3 (restarts 1). The fix works on the real binary. |
| CM13-04 (`service-coordinator-kill-before-commit`) | 3/3 agree: 1 start, 0 restarts. |
| The allowed overcount (`service-worker-kill-before-start`, `service-coordinator-kill-before-start`) | 3/3 and 5/5 agree, with k = 1. |
| Other service scenarios | All agree, measurement for measurement as on rc.5. |
| `h4-no-orphans` | Reproduced, as on rc.4 and rc.5: `service-worker-kill` 3/3, `worker-kill` 2/2, `worker-loss-bound` 1/1. |
| Batch scenarios, `exit-code`, `wait_exit_code` | All agree except `cancel-then-worker-kill`. |
| `cancel-then-worker-kill` | 4 discrepancies (h4 and `orphaned_runs`, 2 runs). These are the same known kind 2 harness error as on rc.4 and rc.5: the kill lands after the Aborts are delivered (ADR-0060 §6a). The harness reports these runs as `success`, because its own check does not cover this. |

**Against rc.5 (ADR-0061 §8).** For every scenario, the set of (property,
verdict) pairs is the same as rc.5's comparison except one:
`service-worker-kill-while-committing`'s `s3b-restart-bound` moved from
reproduced to agree. There are no unexpected differences.

**Caveats.**
- `service-commit-fails` agrees in all 3 runs (4 starts, 2 restarts, k 0).
  These measurements cannot show that a start record's commit actually failed,
  because a failed commit counts nothing. The harness says it held storage past
  both busy timeouts, unlike rc.5's runs 1–3; this comparison relies on that.
- The evidence manifests were not checked with `verify`. That command is
  Java-only (ADR-0041), and Java is not installed on this host.
- There were no Linux runs.

## Consequences

- rc.5 stays judged and predicted as before: CM13-05 remains a real rc.5 defect,
  reproduced 3/3.
- rc.6 closes it, as predicted and as observed in 3 of 3 real runs (§9), with no
  other change in behaviour the model can see.

## Relationships

- **Followed by** [ADR-0057](0057-computemesh-1.3.0-rc.7-model.md), rc.7 and
  the CM13-06 fix.
- **Follows** [ADR-0061](0061-computemesh-1.3.0-rc.5-model.md) §8 and its
  Question 1, answered by the owner with the fix.
- **Extends** [ADR-0052](0052-computemesh-real-system-differential.md) §2 (pins).

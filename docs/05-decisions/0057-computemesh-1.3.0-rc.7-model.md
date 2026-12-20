---
title: "ADR-0057 — A model of ComputeMesh 1.3.0-rc.7 (the CM13-06 fix)"
type: adr
status: open
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0057 — A model of ComputeMesh 1.3.0-rc.7 (the CM13-06 fix)

**Status: proposed.** This work is new commits on the branch
`proposed/computemesh-1.3.0-rc.5-differential` (ADR-0055's branch, draft pull
request #4). It authorizes nothing that ADR-0055 does not: it merges nothing and
touches no ComputeMesh branch, tag, `candidate/*` ref or pull request.

## Context

An independent verification of rc.6 found a counting fault. A service replica
attempt can fail before any process starts: there is no free port, the workspace
or inputs cannot be prepared, the spawn fails, or the broker returns `refused`.
rc.6 still counted such an attempt in `attempts`, and so in `restarts`. One
example: 1 start, `restarts` 6. The owner named this CM13-06 and authorized
1.3.0-rc.7 = rc.6 + the fix (ComputeMesh #24, `c779396`).

rc.7 is frozen as `candidate/1.3.0-rc.7` at
`aceac04239ef3ecf24b111331f604a01ceb236d6` (see ComputeMesh's
`evidence/release-candidates/1.3.0-rc.7/PROVENANCE.md`). `git log f5f01e2..aceac04`
lists `c779396` and the version bump.

## Decision

### 1. The pin

`V1_3_0_RC7` has the name `computemesh-1.3.0-rc.7` and the source
`computemesh@aceac04239ef3ecf24b111331f604a01ceb236d6 (1.3.0-rc.7)`. It is the
sixth entry of `PINS` and the seventh of the scenario file's `MODELS`. Services
are modelled for rc.4 through rc.7.

### 2. The rule, read from the source

- `src/protocol.rs`: `TaskResult` gains an optional field, `started`.
  `Some(false)` means the worker knows nothing ran. `None` is the unknown case,
  and it is what workers older than rc.7 send. It counts as started.
- `src/worker.rs` and `src/isolation.rs`: a result is `not_started()` in these
  cases: the port cannot be assigned, a workspace or input step returns early,
  the spawn fails, or broker isolation is unavailable. A broker `refused`
  result also gives `Some(false)`. A broker `error` still counts, because the
  broker does not say whether the workload ran. The field is set to
  `Some(true)` once the process exists. A timeout or a failed exit therefore
  counts as started.
- `src/scheduler.rs`, `complete`, service branch:
  `if r.started != Some(false) { t.attempts += 1 }`. Everything else is
  unchanged. A failed start backs off like a quick exit (`crash_streak` and
  `restart_backoff`), clears the replica, and is retried under a new lease with
  the same `attempt`. Batch tasks are unchanged: a failed start is still a
  failed attempt.

In the model:

- **Messages.** `Msg::TaskDone` carries `started: bool`. The trace prints
  `started=false` only when it is false, so a trace without such an attempt
  reads byte for byte as before.
- **The fault.** A new cluster key, `start_fails_until` (default 0, never),
  makes every service `Assign` a worker receives before that tick fail before
  any process starts. The worker records `TaskEnded[how=not-started]`, records
  no `TaskStarted`, and sends `TaskDone{success: false, started: false}`. The
  resolved scenario shows the key only when it is set.
- **The rule.** `Scheduler::complete` takes `counts`. The rc.7 coordinator
  (`not_started_no_restart`) passes `counts = started`. Earlier pins pass
  `true`, which is the same as rc.6's coordinator reading `None` from a worker
  that never sent the field.

### 3. The oracle, unchanged, and what it cannot see

`s3b-restart-bound` is unchanged:
`starts − 1 ≤ restarts ≤ starts − 1 + k`, where k counts the sent dispatches
that never started. A pre-start failure is exactly such a dispatch: its
`Assign` was sent, and no `TaskStarted` follows. So each failed try adds 1 to k.

On rc.7's own scenario, both counts fall inside the bound:

- rc.7: 1 start, `restarts` 0, k 3, so `0 ≤ 0 ≤ 3` holds.
- rc.6's counting: 1 start, `restarts` 3, k 3, so `0 ≤ 3 ≤ 3` also holds.

**The owner's bound therefore cannot tell CM13-06's fault from its fix.** The
difference shows only in the `service_restarts` measurement: 0 against the 3
failed tries. The ComputeMesh session expected rc.6 to break `s3b` here, and it
does not. That expectation came from the real rc.6 finding (1 start, restarts
6), not from the bound.

If the real harness counts each failed try in `unstarted_dispatches`, real rc.6
runs would also pass `s3b`. A rule that `restarts` excludes never-started tries
would need a stricter check, such as `restarts ≤ starts − 1 + k_sent_lost`, with
a pre-start failure kept out of k. That is a contract change for the owner. This
ADR does not make it.

### 4. Scenarios: `rust/differential/rc7/`

This directory is `rc6/` with `"model": "computemesh-1.3.0-rc.7"`, plus one
new file, `service-start-fails.json`, which uses 1 worker with 1 slot:

- A service of 1 replica is submitted at tick 5, with `start_fails_until` 60.
- In seed 1, the failed tries reach the worker at ticks 8, 17 and 32. The
  backoff grows 4, 8, 16 ticks, plus the start-record commit.
- The fourth try, at tick 62, starts and stays up.

A test keeps the other 15 files equal to rc.6's, with only the model changed.
The real counterpart is the rc.7 harness's pre-start failure scenario (§8).

### 5. Predictions (20 seeds each)

Every rc.6 scenario predicts under rc.7 exactly as under rc.6. This covers the
batch scenarios (still 1.2.1's) and ADR-0056 §5's service table. The fault is
not set in any of them, so the new rule has nothing to act on.

| Scenario | Outcome | s3b | replica_starts | service_restarts | unstarted_dispatches |
|---|---|---|---|---|---|
| `service-start-fails` (rc.7) | `1:R` 20/20 | holds 20/20 | 1 | **0** | 3 |
| the same run with rc.6's counting (test only) | `1:R` | holds | 1 | 3 | 3 |

### 6. Earlier pins unchanged

All 41 rc.4, rc.5 and rc.6 predictions were regenerated from the committed
scenario files, 20 seeds each. They are byte-identical to the ones in
`differential-observations/1.3.0-rc.{4,5,6}/_chronos-compare-*`. The trace text
is unchanged too, because `started=false` is printed only when false, and no
earlier scenario sets the fault.

### 7. Tests

- `rc7_a_replica_attempt_that_never_started_counts_no_restart` (scheduler):
  a never-started attempt counts nothing, goes back to pending and waits out
  its backoff; a started one counts; a batch task's failed start is still a
  failed attempt.
- `rc7_pre_start_failures_hold_the_bound_and_count_nothing_where_rc6_counts_each`
  (mutation): rc.7 gives `service_restarts` 0. rc.6's counting
  (`run_rules(.., false, ..)`) gives 3. Both hold `s3b`, which pins down §3.
  Without the fault, both give 0.
- `rc7_service_scenarios_predict_rc6_and_no_restart_for_a_start_that_failed`,
  `the_rc7_pin_predicts_every_batch_scenario_as_1_2_1_does`, and
  `every_rc7_scenario_is_its_rc6_file_with_the_model_changed_plus_one`.
- The pin list test now includes rc.7.
- Results: `cargo test --release` gives 655 unit tests and 82 parity tests
  passing. `cargo fmt --check` is clean. `cargo clippy --all-targets -D
  warnings` is clean. `complete` and `task_done` take
  `#[allow(clippy::too_many_arguments)]`, as other functions in the crate do.

### 8. Real runs

The rc.6 harness session builds the rc.7 harness. It adds one scenario for
CM13-06 and runs the campaign. The comparison is recorded in §9.

### 9. Compared against real rc.7 runs

Pending: awaiting the bundles.

## Consequences

- rc.6 stays judged and predicted as before. Under the owner's bound, CM13-06
  is not a violation; it is a difference in a measurement.
- rc.7 is predicted to count no restart for a try that never started, with no
  other change the model can see.

## Relationships

- **Follows** [ADR-0056](0056-computemesh-1.3.0-rc.6-model.md).
- **Extends** [ADR-0052](0052-computemesh-real-system-differential.md) §2
  (pins) and [ADR-0055](0055-computemesh-1.3.0-rc.5-model.md) §3 (the bound,
  unchanged).

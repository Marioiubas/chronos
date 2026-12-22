---
title: "ADR-0057 — A model of ComputeMesh 1.3.0-rc.7 (the CM13-06 fix)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-22
tags: [chronos]
---

# ADR-0057 — A model of ComputeMesh 1.3.0-rc.7 (the CM13-06 fix)

**Status: accepted** by the owner on 2026-12-22, for the model only, through
[ADR-0063](0063-one-computemesh-services-model.md) (question 4): it is the record of what was
built. Its results were re-checked in
[EXP-0062](../06-experiments/EXP-0062-computemesh-rc4-rc7-independent-check.md) (predictions and
differentials reproduced byte for byte; no new real runs). The model has not had an
independent review.

**As proposed.** This work is new commits on the branch
`proposed/computemesh-1.3.0-rc.5-differential` (ADR-0061's branch, draft pull
request #4). It authorizes nothing that ADR-0061 does not: it merges nothing and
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

### 3. The oracle: k is the dispatches lost before they started

`s3b-restart-bound` keeps its form, `starts − 1 ≤ restarts ≤ starts − 1 + k`.
This ADR settles which dispatches k counts. **k is the sent dispatches that no
worker started and that no worker answered.** In other words, the dispatches lost
between the commit and the spawn: a worker crashed or was lost, or the
coordinator restarted. That is the allowance the rc.5 and rc.6 docs and the
owner's bound were written for (ADR-0061 §3).

A pre-start failure is not in k. Its `Assign` reached a running worker, and the
worker answered it: in the model, `TaskEnded[how=not-started]` and
`TaskDone{started: false}`. ADR-0061 §3's wording, "an `AssignSent` but no
`TaskStarted`", read literally, would have counted it.

The rc.7 harness reads k this way too. Its `unstarted_dispatches` counts a
dispatch only if its `Assign` never reached a running worker. Because a worker
logs `running task` before it prepares the workspace, the failed tries read
`started: true` there.

The other reading, that k counts every dispatch whose process never started, was
considered. Under it, rc.6's counting also holds the bound on rc.7's scenario
(restarts 4 ≤ 0 + k 4), so `s3b` could not tell CM13-06's fault from its fix.
The narrower reading:

- matches what the bound was written to allow;
- catches the fault rc.6's verifier found (F-1, "beyond the documented
  allowance");
- changes no earlier prediction, since no earlier scenario has a pre-start
  failure (§6).

It remains a reading of the owner's contract, and the owner can overrule it. If
they take the broader one, the harness's bundles carry what is needed:
`k' = unstarted_dispatches + not_started_attempts`.

A scenario with the fault also reports three measurements, named as the rc.7
harness names them. All three are read before `start_fails_until`:

- `not_started_attempts`: the tries that failed before start;
- `replica_starts_while_failing`;
- `service_restarts_while_failing`: the highest `restarts` the coordinator
  reported.

Scenarios without the fault do not report them, so their outputs are unchanged.

### 4. Scenarios: `rust/differential/rc7/`

This directory is `rc6/` with `"model": "computemesh-1.3.0-rc.7"`, plus one
new file, `service-start-fails.json`. It matches the rc.7 harness's scenario
(tests/differential-rc7, ComputeMesh draft PR #25, harness `33dfb3f`):

- 1 worker with 1 slot, and a service of 1 replica submitted at tick 5.
- `start_fails_until` is 85, horizon 400.
- In the real runs, n2's `workspaces/` is `chmod 0500` from tick 0 to tick 85.
  The service uses `--input`, so every try fails with "failed to start: cannot
  create workspace".
- In seed 1 of the model, the failed tries reach the worker at ticks 8, 17, 32
  and 62. The fifth try, at about tick 127, starts and stays up.
- The harness's trial run also had 4 failed tries, and its fifth try started at
  about tick 90.
- The model keeps its default backoff cap. The real service runs with
  `--max-backoff 4`, so its fifth try comes sooner. The measurements this
  ADR compares do not depend on that timing.

A test keeps the other 15 files equal to rc.6's, with only the model changed.

### 5. Predictions (20 seeds each)

Every rc.6 scenario predicts under rc.7 exactly as under rc.6. This covers the
batch scenarios (still 1.2.1's) and ADR-0056 §5's service table. None of them
sets the fault.

| Scenario | Outcome | s3b | replica_starts | service_restarts | k | not_started_attempts | starts / restarts while failing |
|---|---|---|---|---|---|---|---|
| `service-start-fails` (rc.7) | `1:R` 20/20 | **holds** 20/20 | 1 | **0** | 0 | 4 | 0 / 0 |
| the same run with rc.6's counting (test only) | `1:R` | **fails** | 1 | 4 | 0 | 4 | 0 / 4 |

### 6. Earlier pins unchanged

All 41 rc.4, rc.5 and rc.6 predictions were regenerated from the committed
scenario files, 20 seeds each. They are byte-identical to the predictions in
`differential-observations/1.3.0-rc.{4,5,6}/_chronos-compare-*` (checked with
`cmp`). The narrower k changes nothing there: no earlier scenario has an
attempt that failed before start.

### 7. Tests

- `rc7_a_replica_attempt_that_never_started_counts_no_restart` (scheduler):
  - an attempt that never started counts nothing, returns to pending and
    waits out its backoff;
  - an attempt that started counts;
  - a batch task's failed start is still a failed attempt.
- `rc7_pre_start_failures_count_nothing_where_rc6_counting_breaks_the_bound`
  (mutation test):
  - rc.7 holds `s3b`, with the measurements above;
  - rc.6's counting (`run_rules(.., false, ..)`) fails it, with restarts 4 and
    k 0;
  - without the fault, both pins hold `s3b` and report no while-failing
    measurements.
- `rc7_service_scenarios_predict_rc6_and_no_restart_for_a_start_that_failed`,
  `the_rc7_pin_predicts_every_batch_scenario_as_1_2_1_does`, and
  `every_rc7_scenario_is_its_rc6_file_with_the_model_changed_plus_one`.
- The pin list test now includes rc.7.
- Results: `cargo test --release` gives 655 unit tests and 82 parity tests
  passing. `cargo fmt --check` and `cargo clippy --all-targets -D warnings`
  are clean. `complete` and `task_done` carry
  `#[allow(clippy::too_many_arguments)]`, as other functions in the crate do.

### 8. Real runs

The rc.6 harness session builds the rc.7 harness. It adds one scenario for
CM13-06 and runs the campaign. The comparison is recorded in §9.

### 9. Compared against real rc.7 runs (done, macOS)

**The runs.**
- The rc.7 harness (`tests/differential-rc7` at `33dfb3f`, ComputeMesh draft
  PR #25) ran the frozen rc.7 release binary (aceac04, aarch64-apple-darwin)
  42 times on macOS. Every run reports `success`.
- The observations are stamped against the scenario files of Chronos
  `07cab50`. `service-start-fails` is sha256 `6715b623…ffcb`, and no field
  reads `pending`.

**The comparison.**
- Ran `chronos compare` at `07cab50`, a clean build (`tree=clean`).
- Each scenario's prediction (20 seeds) was compared with all of its runs.
- Reports are in
  `differential-observations/1.3.0-rc.7/_chronos-compare-07cab50/`, with
  per-scenario counts in `totals.txt`.

| | Verdicts |
|---|---|
| Total, 16 scenarios, 42 runs | 988 verdicts: **392 agree, 6 reproduced, 4 discrepancies**, 515 not observable, 71 not exercised |
| **`service-start-fails`** (CM13-06), 3 runs | **all agree 3/3.** Outcome `1:R`, `s3b-restart-bound` pass. `replica_starts` 1, `service_restarts` **0**, `unstarted_dispatches` 0, `not_started_attempts` 4, `replica_starts_while_failing` 0, `service_restarts_while_failing` 0. h3 and h4 are not exercised, as predicted. |
| `h4-no-orphans` | Reproduced, as on rc.4–rc.6: `service-worker-kill` 3/3, `worker-kill` 2/2, `worker-loss-bound` 1/1. |
| `cancel-then-worker-kill` | 4 discrepancies (h4 and `orphaned_runs`, 2 runs). These are the known kind 2 harness error (ADR-0060 §6a), as on rc.4–rc.6. |
| Every other scenario | All agree. |

**Against rc.6 (ADR-0056 §9).**
- The 15 scenarios carried over from rc.6 have exactly the same set of
  (property, verdict) pairs as in rc.6's comparison.
- `service-start-fails` is new.
- There are no unexpected differences.

**What this shows.**
- The real rc.7 binary counts none of the 4 failed tries as a restart. Each
  run's own reading says the same: the task view before the fix reads
  `attempts` 0 with the last error `failed to start: cannot create workspace`.
  The harness samples `restarts` every 500 ms before tick 85, and it never
  rises above 0.
- rc.6 counted each such try (the verifier's F-1). On this scenario, under §3's
  reading of k, rc.6's counting would fail `s3b`, as the mutation test shows.
- This comparison observes rc.7 only. No rc.6 binary was run on this
  scenario.

**Caveats.**
- The model keeps its default backoff cap, while the real service ran with
  `--max-backoff 4`. The try count before tick 85 still agrees (4), and no
  compared value depends on the timing.
- The evidence manifests were not checked with `verify`. That command is
  Java-only (ADR-0041), and Java is not installed on this host.
- There were no Linux runs.

## Consequences

- rc.6 stays predicted as before on its own scenarios. On rc.7's
  `service-start-fails`, rc.6's counting would fail `s3b`: that is CM13-06.
- rc.7 counts no restart for a try that never started. This was predicted and
  then observed in 3 of 3 real runs (§9), with no other change the model can
  see.
- k now explicitly excludes a dispatch that was answered (§3). That is a
  reading of the owner's bound, and the owner can overrule it.

## Relationships

- **Follows** [ADR-0056](0056-computemesh-1.3.0-rc.6-model.md).
- **Extends** [ADR-0052](0052-computemesh-real-system-differential.md) §2
  (pins) and [ADR-0061](0061-computemesh-1.3.0-rc.5-model.md) §3 (the bound;
  §3 here settles which dispatches k counts).

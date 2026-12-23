---
title: "EXP-0070 — Does a test notice when an invariant check stops working? (ADR-0066 P1)"
type: experiment
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# EXP-0070 — Does a test notice when an invariant check stops working? (ADR-0066 P1)

## Question

Chronos's invariant checks report a violation at 85 places in the code. If one of them stopped
reporting, would a test fail? And does each check fail when its rule is broken?

## Kinds of result

**Tests of Chronos's own checks.** The controls are traces written by hand, not runs of a model
and not runs of ComputeMesh. They show that a check speaks when its rule is broken. They do not
show that the rule is the right one, or that ComputeMesh keeps it.

## Method

| Item | Value |
|---|---|
| Code before | `687cb87`, whose Rust code is the starting point |
| Environment | Rust 1.97.0, release build, Linux x86_64, 4 cores |
| Places | 41 in `consensus/invariants.rs`, 28 in `computemesh/check.rs`, 13 in `computemesh/service_check.rs`, and the 3 `restarts` contracts in `computemesh/restart_check.rs` |
| Before | Each place silenced alone; its module's tests run, then the whole library suite (735 tests) if none failed. `tests/*.rs` were not run |
| After | Each place silenced alone; only the new controls run |
| Data | `docs/06-experiments/data/exp-0070/`: `silencing.csv` (one row per place), `silence.patch`, `silence.sh`, `restored-cancel.json` |

A control is a valid trace with one change, or a short trace, that must give that place's message
exactly once. It must also fail no other check, unless the control names it. For example, a
second result for a lease that its first result released breaks both `i5` and `i3`.

The valid ComputeMesh traces exercise every check and break none.

To repeat the second sweep, apply `silence.patch` in a scratch copy of the commit that adds this
record, then run `silence.sh` from its `rust/` directory. No output line may end without a test name. The patch
also holds the two switches used for `i7` below: `FIX_I7=1` corrects it, `BREAK_RESTORE=1` makes the model forget a cancel.

## Observations

**Before and after.**

| Code | Places | Silent unnoticed before | After |
|---|---|---|---|
| Raft (`invariants.rs`) | 41 | 4 | 0 |
| ComputeMesh batch (`check.rs`) | 28 | 23 | 0 |
| ComputeMesh services (`service_check.rs`) | 13 | 1 | 0 |
| `restarts` contracts | 3 | 0 | 0 |
| **Total** | **85** | **28** | **0** |

- The 4 Raft places all concern expired sessions.
- The service place is `s6`: a stopped service that places a replica again.
- ADR-0066 counted checks and found ten of 15 batch checks unguarded. This sweep counts places. A
  check with several places can be noticed at one and not at another, as `h3` was.
- `exit-code` is not an invariant but a comparison with a real run. With its discrepancy silenced, two
  existing tests fail.

**A new check cannot arrive alone.** One test compares the controls with the check names each model
version reports. It also counts the reporting places in the source.

**One check is wrong: `i7-no-requeue-after-cancel`.** Its rule is "a cancelled job is never
requeued". The check forgets all cancels when the coordinator restarts, and does not take them back
from the jobs restored as cancelled. In a hand-written trace, a job restored as cancelled is then
assigned again, and no batch check reports it. For services, `s6` has the same rule and does remember the stop; a
test shows it.

What was measured about it:

| Question | Result |
|---|---|
| Does any recorded output depend on it? | No. With `i7` corrected in a scratch copy, every library test and all five integration test files pass, except the test that records the gap. They include the 718 baseline outputs, the 45 committed service predictions of EXP-0067 and EXP-0068, and Java parity |
| Which recorded scenarios have a cancel and then a coordinator restart? | One prediction, `service-stop-not-saved`, and seven baseline probe files |
| Would a broken restore go unnoticed? | Not in the runs tried. With the model made to forget the cancel at a restart, 29 of 30 restart times fail a check under `computemesh-1.2.1` and `computemesh-1.3.0`, with today's `i7` and with the corrected one. In the run looked at closely, `i9` caught it. The 30th, tick 31, is no miss: the coordinator crashes before the cancel is committed, so there is nothing to restore |
| Do the real harnesses have the same gap? | No. Both the rc.9 and the 1.3.0 harness judge `i7` from processes that start after the cancel, and a restart resets nothing |

So the gap is real but was covered in practice. It matters if a job is restored correctly and is
then assigned again. No recorded run tests that.

## Interpretation

- Every place now has a test that fails when it goes silent, so P1's criterion is met.
- **`i7` is a model error (ADR-0052 §7, kind 1).** It is not corrected here. Correcting it
  changes what the recorded model names mean, so it needs a new model version. A test pins what it does today.
- Triage so far: no past verdict changes, on the outputs that the test suite recomputes.

## Limitations

- The traces were written by the author of the checks, with the same reading of ComputeMesh. An independent reviewer is
  still needed.
- A control shows one way to break a rule. A check may still miss another way, as `i7` does.
- Counting places does not notice a condition made too narrow inside a place that still works.
- The observation campaigns (EXP-0048 to EXP-0069) were not compared again under the corrected `i7`. Their
  verdicts come from predictions, and the committed ones recomputed by tests are those of EXP-0067 and EXP-0068 and the baseline's.

## Afterwards

The owner decided the same day to correct `i7` under a new name, `computemesh-1.3.0+m2`
([ADR-0067](../05-decisions/0067-i7-across-restarts.md)). EXP-0069's runs were then compared again: no verdict
changed. The test that recorded the gap now checks both forms.

## AI assistance

Written by Claude Code. The student should be able to explain why a check that never fails proves
little, and why `i7` was left as it is instead of being quietly corrected.

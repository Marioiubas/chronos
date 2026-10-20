---
title: "EXP-0004 — Foundation audit mutation probe"
type: experiment
status: verified
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# EXP-0004 — Foundation audit mutation probe

## Question and hypothesis

Does the registered test suite detect a single deliberately injected defect in each
documented scheduler/time contract? Hypothesis: every mutant below makes at least
one registered test fail. A mutant that leaves every test passing is a counterexample
and identifies an untested contract.

## Method and controls

Copy `src/` into a scratch directory, apply exactly one textual mutation, and run
the suite. Mutants:

| ID | Contract attacked | Mutation |
|---|---|---|
| M1 | Drain no more than `maxEvents` | `processed == maxEvents` → `processed > maxEvents` |
| M2 | Current tick is schedulable | Past check `< 0` → `<= 0` |
| M3 | Insertion-sequence tie breaker | Remove `.thenComparingLong(sequence)` |
| M4 | Callback failure freezes | Remove `failed = true` |
| M5 | No recursive advancement | Reentrancy guard → `if (false)` |
| M6 | Budget must be positive | `maxEvents <= 0` → `< 0` |
| M7 | Failure propagates | Remove `throw failure` |
| M8 | Action observes its own tick | Assign `now` after the action instead of before |
| M9 | Time is non-negative | `ticks < 0` → `ticks < -1` |
| M10 | Freeze covers undeclared checked failures | Revert catch to `RuntimeException \| Error` |

Fixed inputs; no RNG. The probe is a manual audit procedure, not part of `verify`.

## Reproducibility record

Executed 2026-10-20 in a Claude Code cloud session. Linux 6.18 x86_64, Ubuntu
24.04.5 LTS, OpenJDK 21.0.12.1 (Ubuntu build). **JDK 25 was unavailable**: none
installed and the session's network policy denied JDK download hosts. The probe
therefore used a scratch copy of `tools/Chronos.java` changed in exactly three
places: version guard 25 → 21, `--release 25` → `--release 21`, and the build
directory. Command per mutant: `java <scratch>/Chronos.java test` from the mutant copy.
Runs 1–2 are diagnostic evidence on Java 21 bytecode, not the Java 25 acceptance check.

Run 3 repeated the probe the same day after the session obtained Eclipse Temurin
25.0.4.1+1 (checksum-verified). It used the **unmodified** `tools/Chronos.java test`
at `6c17477`, plus an unmutated control copy (comment-only change).

## Observations

**Run 1 — base `256022f`, 13 registered cases:** M2–M9 killed. **M1 survived**
(13 passed, 0 failed): running `maxEvents + 1` events was undetected because every
budget test either fit its queue in the budget or used a self-rescheduling loop
whose pending count is 1 regardless of how many events ran.

**Pre-fix test run:** the new `undeclaredCheckedFailureAlsoFreezes` case failed on
unchanged scheduler code at its `failed()` assertion: an undeclared checked exception
propagated unchanged but did not freeze the scheduler. The new budget case passed.

**Run 2 — `5d7a3d2`, 15 registered cases, clean tree:** all ten mutants killed.

| Mutant | Run 1 (13 cases) | Run 2 (15 cases) | Killing cases in run 2 |
|---|---|---|---|
| M1 | **survived** | killed | `budgetExecutesExactlyMaxEventsBeforeStopping` |
| M2 | killed | killed | five ordering/nesting/budget/recursion cases |
| M3 | killed | killed | `ordersByTimeThenInsertionSequence` only |
| M4 | killed | killed | both failure cases and both recursion cases |
| M5 | killed | killed | both recursion cases |
| M6 | killed | killed | `validatesArgumentsBeforeQueueMutation` |
| M7 | killed | killed | both failure cases and both recursion cases |
| M8 | killed | killed | step, budget, and both failure cases |
| M9 | killed | killed | `rejectsNegativeTime` |
| M10 | not probed | killed | `undeclaredCheckedFailureAlsoFreezes` |

**Run 3 — `6c17477` (code identical to `5d7a3d2`), Java 25, unmodified utility:**
the control passed 15/15. All ten mutants were killed, with the same pass/fail
counts per mutant as run 2.

## Analysis and limitations

The hypothesis was rejected for the original suite (M1) and supported for the fixed
suite at `5d7a3d2` for these ten hand-chosen mutants, on Java 21 and Java 25. Ten
mutants are not an exhaustive mutation analysis; other defects can still escape. M3
is detected by one test whose failure depends on `PriorityQueue` heap layout for
three events; a different heap implementation could mask it. Java 25 gate evidence
is in [verification](../01-project/verification.md).

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | `256022f` | M1 survived; 8 of 9 probed mutants killed (JDK 21 diagnostic) |
| 2026-10-20 | `5d7a3d2` | 10 of 10 mutants killed (JDK 21 diagnostic) |
| 2026-10-20 | `6c17477` | Control passed; 10 of 10 mutants killed (Temurin 25, unmodified utility) |

[Methodology](methodology.md) · [Engine contract](../02-architecture/deterministic-engine.md) ·
[Testing strategy](../02-architecture/testing-strategy.md)

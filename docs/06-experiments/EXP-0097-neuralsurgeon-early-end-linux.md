---
title: "EXP-0097 — Does NeuralSurgeon's repair for runs that end early hold? (ADR-0073)"
type: experiment
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# EXP-0097 — Does NeuralSurgeon's repair for runs that end early hold? (ADR-0073)

## Question

NeuralSurgeon's session repaired T13 and T14 of the [fourth request](neuralsurgeon-fourth-request.md). Do the repairs hold on Linux, and did they break anything?

**Answer: T13 holds. T14 holds for what was reported, with a small gap left.** If a run ends in the 0.4 ms between an analysis's last look and its writing, the file of a part of the run still replaces the file of the whole (T15). And the UI shows a run that was never analyzed like a healthy one (T16). Both are in the [fifth request](neuralsurgeon-fifth-request.md). Nothing that was tried got worse.

## Kinds of result

Implementation tests: NeuralSurgeon's own suite, and trials on the real program. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Before | `de4f3687d6dcc5035ac9fdf4fbbe1f4e749a066bc4fac85b3dbc1972eff77eb4` ([EXP-0096](EXP-0096-neuralsurgeon-run-record-model.md)) |
| Tested | `c19281ca7ad43236bfa97be2be31da99d7f9ee3ec62efe89041ec373f22e0623`, [NeuralSurgeon pull request 13](https://github.com/Marioiubas/NeuralSurgeon/pull/13) |
| `main` at the time | `a8234960d98051ad8c28eb87b6ffa84f4512e31e66fc5d4135a2f72f860494b9`: **the pull request was merged already, before this test.** The same files |
| Machine | Linux x86_64 container, 4 cores, no GPU. Python 3.13 with torch 2.16.0 (CPU); Python 3.10 with torch 2.1.2 |

## NeuralSurgeon's own checks, run here

| Check | Result |
|---|---|
| The whole suite, torch 2.16 | 491 passed, 0 failed, 3 skipped |
| The whole suite except `test_integrations`, torch 2.1 | 435 passed, 0 failed, 30 skipped |
| ruff, its format check, mypy | clean |
| The bug zoo | 35 of 35; with torch 2.1, 32 of 32 and 3 skipped |
| The two tests of the fourth request, as they were sent | 13 of 13, with both versions of torch. Before: 10 of 13 failed |

The owner reported that NeuralSurgeon's CI is green on `c19281c`. This session has no access to it and did not see it.

## T13: a run that ended early

`load_snapshot` now makes the missing scheduler step and says so, if the scheduler had stepped after every optimizer step before. Otherwise it warns that the user may have to. That is a guess about the loop, so it was tried on random ones: one or two optimizers, one or two schedulers of nine kinds, some of them stepping only now and then, with and without a gradient scaler, ended at a random place and resumed from the last snapshot. Output: [`early-loops.txt`](data/exp-0097/early-loops.txt).

| Ended by `stop`, `max_steps` or an error | Resumed runs | Exact | Not exact, and it warned | **Wrong, no warning** |
|---|---|---|---|---|
| Before | 589 | 363 | 0 | **226** |
| `c19281c` | 1,039 | 904 | 135 | **0** |
| `c19281c`, torch 2.1 | 484 | 431 | 53 | **0** |

- **Is the advice in the warning right?** With one optimizer and no scaler, a second script did what the warning says. **495 of 505 were then exact.** The other 10 all have two schedulers on one optimizer, which the loop steps in another order than they have in `state=`. The warning also says to take an older snapshot if the loop would not have made the step; that was so in 7 more.
- **`break` right before `scheduler.step()`** is a normal end for the recorder. 17 of 305 such loops at `c19281c` were wrong without a warning (13 with torch 2.16, 4 with 2.1). The README says when.
- **No harm after a normal end:** 297 of 297 exact. Three had a warning that was not needed, and one with torch 2.1.
- The snapshot before the last one was exact every time, in all four series.

## T14: findings of a part of the run

The end of a run now removes `findings.json` before it writes the last `meta.json`, and an analysis that finds the run ended starts again. The two cases that were reported are gone: the file is missing, which means "not analyzed".

**The gap.** Two real processes for 45 s: one makes short runs with a NaN in the last step, and the other analyzes the newest live run without a pause. Output: [`analysis-race.txt`](data/exp-0097/analysis-race.txt).

| Runs that ended `ok`, and whose file leaves out the NaN | Before | `c19281c` | `analyze` does not write for a live run (a trial on a copy, 30 s) |
|---|---|---|---|
| The run's own findings find no room | 145 of 379 | **9 of 379** | 0 of 256 |
| Nothing disturbed | 0 of 520 | 0 of 516 | not run |

- With the analysis held at that place by hand, it happens also when nothing else is disturbed: the run ends normally, and then the file of a part replaces its own.
- The gap is 0.4 ms in the middle, and up to 40 ms on a busy machine. The full disk was faked in the training process.
- **T16:** the command `ls` says "not analyzed", but the UI's list counts 0 errors for such a run.

## The older repairs

The random loops with several optimizers of [EXP-0095](EXP-0095-neuralsurgeon-leftover-gradients-linux.md), with new seeds: 1,010 loops, half of them killed. **Recording never changed a training.** Wrong without a warning were 6 snapshots of one loop, and 9 of three killed loops. They were wrong in the same way before this repair, and they are of the kinds that the README lists under "What goes unnoticed". T3 to T5 were not tried again by hand; the repair does not touch their code, and their tests are in the suite.

## Limits

One machine, small networks, no GPU. The ends in the random loops are exceptions inside one process. NeuralSurgeon's change, its tests and these trials were all made by AI agents. **No separate AI review was made**; I read the whole change myself.

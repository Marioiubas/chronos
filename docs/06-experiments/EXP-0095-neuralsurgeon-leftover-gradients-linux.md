---
title: "EXP-0095 — Does NeuralSurgeon's repair for leftover gradients hold? (ADR-0073)"
type: experiment
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# EXP-0095 — Does NeuralSurgeon's repair for leftover gradients hold? (ADR-0073)

## Question

NeuralSurgeon's session repaired T11 and T12 of the [third request](neuralsurgeon-third-request.md). Do the repairs hold on Linux, and did they break anything?

**Answer: both hold, and nothing that was tried got worse.** T11 now warns, and T12 is exact. No new fault was found, so there is no further request. From Chronos's side, pull request 12 is ready to merge.

## Kinds of result

Implementation tests: NeuralSurgeon's own suite, and trials on the real program. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Before | `4ca0d92402a96acf952449bd091e8b5e331656175ef1333cb159816acb4f2218` ([EXP-0094](EXP-0094-neuralsurgeon-two-optimizers-linux.md)) |
| Tested | `6264cbb0ea230d1917602f73c6fe37e0f22c5832be68370557754239280b74e9`, two commits later, draft [NeuralSurgeon pull request 12](https://github.com/Marioiubas/NeuralSurgeon/pull/12) |
| Trial merge | With `59e7ed0fd7247679dc42034846691d0b5b0ee45dedb998b28a0bef05a426bdbf` of `claude/friendly-thompson-co74i6`, tree `08dc48f19f9375650b729298803666d23a94d2e5d4e7fc0ca8919b46a509b6e8`. No conflict. **Local, never committed or pushed** |
| Machine | Linux x86_64 container, 4 cores, no GPU. Python 3.13 with torch 2.16.0 (CPU); Python 3.10 with torch 2.1.2, NumPy 1.24 and pyarrow 14 |

## NeuralSurgeon's own checks, run here

| Check | Result |
|---|---|
| The whole suite, torch 2.16 | 386 passed, 0 failed, 3 skipped |
| The whole suite except `test_integrations`, torch 2.1 | 332 passed, 0 failed, 28 skipped |
| The whole suite, trial merge | 906 passed, 0 failed, 31 skipped |
| ruff, its format check, mypy | clean |
| The bug zoo | 35 of 35; with torch 2.1, 32 of 32 and 3 skipped |

The two tests of the third request are in the suite, unchanged. The owner reported that NeuralSurgeon's CI is green on `6264cbb`. This session has no access to it and did not see it.

## The faults again

| | Before, `4ca0d92` | `6264cbb` |
|---|---|---|
| **T11**, a generator that adds up gradients over 4 iterations | 18 of 24 snapshots wrong without a warning | **0 without a warning.** The same 18 are not exact, and `load_snapshot` says so; it warns for the other 6 too. Over 2 iterations: 12 of 24, all told |
| **T12**, a kill while gradients are left over | The newest snapshot wrong, 10 of 10 | **Exact, 10 of 10,** without a warning |
| T1, 28 snapshots each, 15 kinds of schedule | exact | exact. Older snapshots: as in EXP-0093 |
| T1, killed at a random moment, one optimizer | 48 of 48 exact | 48 of 48 exact, no damaged file |
| T3, full disk, five cases | never healthy | never healthy; the training always ended normally |
| T4, two and four at once | 0 of 18 shared a directory | 0 of 18 |
| T5, registrations at the same time | 0 of 36 wrong | 0 of 36 wrong; the lock is free after a kill, 5 of 5 |
| T8 and T9, on the trial merge | hold | 5 of 5; 720 random steps, 0 wrong |
| T10, two optimizers that both step each time | 28 of 28 exact | 28 of 28 exact |

## The loops that were wrong before

The 75 random loops with a silent case in EXP-0094 were made again, from the same seeds, and all their snapshots were tried: **185 silent cases became 18.** In 17 of them the snapshot covers more than one iteration, because steps are counted on the
first optimizer, as the README says; resumed after those iterations it is exact. The last is a killed run of a kind that the README now names (below).

## New random loops

The script of EXP-0094 with new seeds, and a second one that adds gradient scalers, with steps that the scaler skips, and closures. Passed means: exact, or `load_snapshot` warned.

**The control:** on `4ca0d92` the second script finds 153 silently wrong snapshots in 93 loops.

| On `6264cbb` | Loops | Exact | Not exact, and it warned | **Wrong, no warning** | Covers several iterations, no warning |
|---|---|---|---|---|---|
| Run to the end | 198 | 1,657 | 315 | **0** | 0 |
| Run to the end, with scalers and closures | 158 | 1,261 | 338 | **0** | 0 |
| Run to the end, torch 2.1 | 101 | 822 | 132 | **0** | 2 |
| Killed at a random moment | 283 | 937 | 133 | **0** | 16 |
| Killed, with scalers and closures | 252 | 699 | 168 | **1** | 10 |

In the first script's loops with the same steps in every iteration, all 572 snapshots of runs that ended are exact; 82 of them have a warning that was not needed. In the second script's, 492 are exact, and 36 are not and warn: five odd loops, such as one with a
backward pass after the last step. Recording never changed a training: 0 of 992 loops.

**The one wrong snapshot without a warning** is of a loop in which an optimizer comes first, is left out in the very first iteration only, and the run is killed right after. The README names exactly this case under "What goes unnoticed with several
optimizers". Nothing is asked for.

In 11 killed runs there was only one snapshot and its scheduler state was not written yet; `load_snapshot` refuses with a clear message. That is right.

## What stays as it is, and is documented now

- `scheduler.step()` also in iterations without an optimizer step: 11 of 12 not exact, no warning.
- One optimizer, and gradients that are never cleared: not saved. Not measured again.
- The README's list of what goes unnoticed: a loop whose first iteration differs from the others can mislead the recorder, mostly when the run is killed early.

## Limits

One machine, small networks, no GPU, one process per training. The kills in the random loops are copies of the directory between two operations, not killed processes. NeuralSurgeon's change, its tests and these trials were all made by AI agents. **No
separate AI review was made**; I read the whole change myself. `main` was still `6f4e202` at the time of the test.

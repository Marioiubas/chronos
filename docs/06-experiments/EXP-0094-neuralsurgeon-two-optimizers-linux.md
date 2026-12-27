---
title: "EXP-0094 — Does NeuralSurgeon's repair for several optimizers hold? (ADR-0073)"
type: experiment
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# EXP-0094 — Does NeuralSurgeon's repair for several optimizers hold? (ADR-0073)

## Question

NeuralSurgeon's session repaired T10 of the [second request](neuralsurgeon-second-request.md): a snapshot of a training with two optimizers was half a step. Does the repair hold on Linux, and did it break anything?

**Answer: T10 is repaired, and nothing that was tried got worse.** Loops chosen at random found two narrower cases that still go wrong without a warning, T11 and T12. Both were wrong before the repair too. They are in the
[third request](neuralsurgeon-third-request.md).

## Kinds of result

Implementation tests: NeuralSurgeon's own suite, and trials on the real program. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Before | `563ab3fc854db0f52e08a7e01ae191c0414c7e86f05f9804ea6116a248140076` ([EXP-0093](EXP-0093-neuralsurgeon-repair-linux.md)) |
| Tested | `4ca0d92402a96acf952449bd091e8b5e331656175ef1333cb159816acb4f2218`, two commits later, draft [NeuralSurgeon pull request 12](https://github.com/Marioiubas/NeuralSurgeon/pull/12) |
| Trial merge | With `00092c3141b83591741a05e40ea4dc951025dc56663ae535f21fd3ea502f5607` of `claude/friendly-thompson-co74i6`, tree `3a12564545b34258734514e644f04a03886f2eed4ec4b0ecd25daee3027dc3d6`. No conflict. **Local, never committed or pushed** |
| Machine | Linux x86_64 container, 4 cores, no GPU. Python 3.13 with torch 2.16.0 (CPU); Python 3.10 with torch 2.1.2, NumPy 1.24 and pyarrow 14 |

## NeuralSurgeon's own checks, run here

| Check | Result |
|---|---|
| The whole suite, torch 2.16 | 329 passed, 0 failed, 3 skipped |
| The whole suite except `test_integrations`, torch 2.1 | 279 passed, 0 failed, 24 skipped |
| ruff, its format check, mypy | clean |
| The bug zoo | 35 of 35; with torch 2.1, 32 of 32 and 3 skipped |
| The whole suite, trial merge | 848 passed, **1 failed**, 31 skipped: `test_l2_l3_the_lab_is_clean`. It fails on `00092c3` alone too, so it is not from this repair. It passes on that branch's newer commit `581eeaf` |

The owner reported that NeuralSurgeon's CI is green on `4ca0d92`. This session has no access to it and did not see it.

## The earlier faults again

| | Result on `4ca0d92` |
|---|---|
| T1, 28 snapshots each, 15 kinds of schedule | All exact. Snapshots written before the repairs: as in EXP-0093 |
| T1, killed at a random moment, one optimizer | 48 of 48 exact, no damaged file |
| T3, full disk: in the middle, until the end, from the start, with snapshots, with events | The training always ended normally; no run with lost data ended as healthy |
| T4, two and four at once | 0 of 18 shared a directory |
| T5, registrations at the same time | 0 of 36 wrong; the lock is free after a kill, 5 of 5 |
| T8 and T9, on the trial merge | 5 of 5; 720 random steps, 0 wrong |
| **T10, two optimizers that both step each time** | **28 of 28 exact.** Snapshots from before the repair: it warns, 28 of 28 |

## Random training loops

A script makes a random loop with two or three optimizers: which one steps when, one shared backward pass or one each, when the gradients are cleared, with or without schedulers, dropout and batch norm. It records eleven iterations with a snapshot
of each step, resumes from every snapshot, and compares the final weights and optimizer states bit for bit. Passed means: exact, or `load_snapshot` warned.

**The control:** on `563ab3f` the same script finds 159 silently wrong snapshots in 27 loops.

| On `4ca0d92`, runs that ended normally, 952 loops | Snapshots |
|---|---|
| Every iteration has the same steps | **2,739 of 2,739 exact**; 307 of them with a warning that was not needed |
| Other loops, exact | 5,373; 1,639 of them with a warning |
| Other loops, not exact, and it warned | 1,209 |
| Other loops, **not exact, no warning** | **140** |
| Snapshots inside an iteration, not judged | 2,794 |

Of the 140, 122 have a backward pass after the last step of the iteration (T11). In 7 a scheduler steps in an iteration without a step of the first optimizer. In the other 11 the snapshot holds more than one iteration,
because steps are counted on the first optimizer, as the README says.

Killed at a random moment, 507 loops: 42 more silent cases. 12 of them have none of these causes; 10 of the 12 have the same steps in every iteration. They led to T12. With torch 2.1, 108 loops gave the same picture: no loop with the same steps each time was wrong, and 14
other snapshots were silently wrong.

Recording never changed a training: 0 of 1,567 loops.

## What is still not exact, without a word

| | Seen | Cause |
|---|---|---|
| **T11, a GAN whose generator adds up gradients** over 4 iterations | 18 of 24 snapshots; over 2 iterations, 12 of 24 | The snapshot saves the gradients as they are at the first backward pass after the step. The generator's own backward pass of the same iteration comes later and is missing. **Tried:** with those gradients put back by hand, 23 of 23 are exact; as loaded, 5 of 23 |
| **T12, a kill while gradients are left over** | The newest snapshot, 10 of 10. The one before it is exact | The gradients are only in the second file, which is written at the next step. When it is missing, nothing is said |
| One optimizer, and a scheduler that steps in iterations in which the optimizer does not | 11 of 12, for gradients added up over 4 batches with `scheduler.step()` after each | The second file has the scheduler's state from just before the next optimizer step. Small; a sentence in the documentation is enough |
| One optimizer, and gradients that are never cleared | 23 of 24 | Gradients are saved only with several optimizers. Usually a bug in the training. A sentence is enough |

The README of `4ca0d92` says of T11's kind of loop: "Snapshots of iterations in which it did not step are not in doubt." T11 shows that they are.

## Limits

One machine, small networks, no GPU, one process per training. The random loops use neither closures nor a gradient scaler; for those there are only NeuralSurgeon's own tests. The kills in the random loops are copies of the directory
between two operations, not killed processes. The sorting of the 140 cases is by the shape of the loop; the cause was tried only for T11's example. NeuralSurgeon's change, its tests and these trials were all made by AI agents. **No separate AI
review was made**; I read the whole change myself.

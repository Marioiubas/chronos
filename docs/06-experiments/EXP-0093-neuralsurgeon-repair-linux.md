---
title: "EXP-0093 — Does NeuralSurgeon's repair hold on Linux? (ADR-0073)"
type: experiment
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# EXP-0093 — Does NeuralSurgeon's repair hold on Linux? (ADR-0073)

## Question

NeuralSurgeon's session repaired the seven faults of the [repair request](neuralsurgeon-repair-request.md). Do the repairs hold on Linux, and did they break anything?

**Answer: all seven hold, and nothing that was tried got worse.** The trials found one more fault, T10, which is older than the repair: a snapshot of a training with two optimizers is taken before the second one has
stepped, so resuming from it is not exact. It is in the [second request](neuralsurgeon-second-request.md).

## Kinds of result

Implementation tests: NeuralSurgeon's own suite, and trials by hand on the real program. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Before | `6f4e202382d7b98fb6249fb90953b52b5bff42d5471436ad369a3bf9d4aab941`, `main` |
| T1 to T5 | `563ab3fc854db0f52e08a7e01ae191c0414c7e86f05f9804ea6116a248140076`, three commits on `6f4e202`, draft [NeuralSurgeon pull request 12](https://github.com/Marioiubas/NeuralSurgeon/pull/12) |
| T8 and T9 | `55b9143732c30362eec1e40e67c2df8a3857ffc7ca10779ad4d48f9b7ab1cfe8`, on `claude/friendly-thompson-co74i6` |
| Trial merge | Both together, tree `25493b0e4858131ab804be4d198355906f01a1c8ab08131df5d0694b25aa25d1`. No conflict. **Local, never committed or pushed** |
| Machine | Linux x86_64 container, 4 cores, no GPU. Python 3.13 with torch 2.16.0 (CPU); Python 3.10 with torch 2.1.2, NumPy 1.24 and pyarrow 14 |

## NeuralSurgeon's own checks, run here

| Check | `563ab3f` | `55b9143` | Trial merge |
|---|---|---|---|
| The whole suite, torch 2.16 | 265 passed, 0 failed, 3 skipped | 725 passed, 0 failed, 31 skipped | 770 passed, 0 failed, 31 skipped |
| The whole suite except `test_integrations`, torch 2.1 (as its CI does) | 220 passed, 0 failed, 19 skipped | not run | not run |
| ruff, its format check, mypy | clean | clean | not run |
| The bug zoo, torch 2.16 | 35 of 35 | not run | not run |
| The bug zoo, torch 2.1 | 32 of 32, 3 skipped | not run | not run |

Skipped: what needs Apple hardware, CodeProof, a Rust engine that was not built, or packages that were not installed. **NeuralSurgeon's CI was not looked at:** this session has no access to it.

The 11 tests of the request, on the trial merge: 10 pass. The eleventh, for T9, calls the old `promote()`, which that branch no longer has. NeuralSurgeon replaced it with tests for the new one, and those pass.

## The faults again

| | Before | After |
|---|---|---|
| T1, resume from each of 28 snapshots, 15 kinds of schedule | 0 exact | **15 exact**, with torch 2.1 too |
| T1, a scheduler and a gradient scaler together | not tried | exact from 28 of 28 |
| T1, snapshots written before the repair | | Exact for 13 of the 15. The other two also change the momentum; for them it warns, 28 of 28 each |
| T1, killed at a random moment, then resumed | 49 of 54 exact, chosen kills included | **48 of 48 random kills exact**; no damaged file |
| T2, `verify()` that compared nothing | `exact` | `no_reference` |
| T3, disk full in steps 20 to 39 of 60 | `ok`, no findings | `ok` with a `lost_records` warning; 20 steps counted |
| T3, the same with a fault placed in the gap | no findings | the same warning |
| T3, disk full until the end | not tried | The training ends normally and the run stays `running`, never `ok` |
| T3, disk full, with snapshots or events of its own | an event ended the training | It ends normally; failed snapshots are in the record, and the older ones stay |
| T4, two at once with one name | 9 of 24 shared a directory | **0 of 24.** Two with the default name: 0 of 12. Four at once: 0 of 6. All runs complete |
| T5, two at once, first time | one failed, 12 of 12 | 0 of 12 |
| T5, two at once, digests cached | the same version, 9 of 12 | 0 of 12. Four at once: 0 of 6 |
| T5, killed while it holds the new lock | | The one waiting goes on at once, 5 of 5, and the killed one can be repeated |
| T8, killed while it copies 300 MB | refused afterwards, 3 of 3 | can be repeated, 5 of 5. Three copies at once: one good file |
| T9, promotions and rollbacks | `KeyError` | 60 random sequences, 720 steps: each as expected |

Training without a scheduler, and with a rate set by hand before each step, was exact before and still is.

## What is still not exact

| | Seen | Judgement |
|---|---|---|
| **T10, two optimizers** | Not exact from 28 of 28 snapshots, also without a scheduler, before and after the repair. The snapshot of step 10 holds the first optimizer's weights from after step 10 and the second's from after step 9. No warning. `verify()` does say `diverged` | **A fault.** The README says that steps are counted on the first optimizer, but not that a snapshot is then half a step |
| `scheduler.step()` before `optimizer.step()` | 28 of 28 | PyTorch itself warns about this order. A sentence in the documentation is enough |
| Settings changed by hand after the step, without `state=` | 28 of 28 (weight decay) | The new file is only written when `state=` is used. Small |

## Limits

One machine, small networks, no GPU, one process per training. The random kills are kills of a process, not a loss of power. The author's tests and mine were both written by AI agents. **No separate AI review of the repair was made**; I read the
whole change myself. A part of the kill trials and of T4's first ran while the test suites used the machine and hit its time limit; those parts were run again from the start.

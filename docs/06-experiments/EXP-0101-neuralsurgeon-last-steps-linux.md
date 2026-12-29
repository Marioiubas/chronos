---
title: "EXP-0101 — Do NeuralSurgeon's repairs of T17 to T19 hold on Linux? (ADR-0073)"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# EXP-0101 — Do NeuralSurgeon's repairs of T17 to T19 hold on Linux? (ADR-0073)

## Question

NeuralSurgeon repaired T17 to T19 of the [sixth request](neuralsurgeon-sixth-request.md). Do the repairs hold on Linux, and did they break anything?

**Answer: all three hold, and nothing that was tried got worse.** One moment is left in which a finished run can have findings about a part of itself. NeuralSurgeon's documents name it, and in the 85,795 orders of the last steps that were tried it was the only one.

**Added the same day:** the model of this commit then showed one more, T20 ([EXP-0102](EXP-0102-neuralsurgeon-kept-model.md)). There the run stands still, an analysis looks, and the run trains further before it ends. The orders here start after the last step, so they could not show it.

## Kinds of result

Implementation tests: NeuralSurgeon's own suite, and trials on the real program. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Before | `1c74c4f7d6024c1297a49c81cb1db77612b20c1a022ec23918d7931c6322f0af` ([EXP-0098](EXP-0098-neuralsurgeon-findings-file-linux.md)) |
| Tested | `afa2700607fc973e22392ae176049125bf2dc26c5e097710320e804e12c0b590`, `main` after [pull request 15](https://github.com/Marioiubas/NeuralSurgeon/pull/15), which the owner merged |
| Machine | Linux x86_64 container, 4 cores, no GPU. Python 3.13 with torch 2.16.0 (CPU); Python 3.10 with torch 2.1.2 |

## NeuralSurgeon's own checks, run here

| Check | Result |
|---|---|
| The whole suite, torch 2.16 | 515 passed, 0 failed, 3 skipped |
| The whole suite except `test_integrations`, torch 2.1 | 455 passed, 0 failed, 34 skipped |
| ruff, its format check, mypy | clean |
| The bug zoo | 35 of 35; with torch 2.1, 32 of 32 and 3 skipped |
| The tests of the sixth request, as they were sent | 5 of 5 pass; at `1c74c4f`, 4 of 5 fail, as the request said |

CI on `afa2700` has eight jobs, and GitHub lists each as a success. The owner reported that, and this session looked it up.

## T17: the heartbeat stays until the run has ended

The end of a run now keeps the heartbeat, writes one more, removes older findings, writes the last `meta.json`, removes findings again, and only then takes the heartbeat away. As in EXP-0098, **every order** was tried in which this and an analysis can take their steps. The run has a NaN in its last step. Output: [`orders.txt`](data/exp-0101/orders.txt).

| `afa2700` | Orders | End with `ok` and findings of a part | Have both for a while |
|---|---|---|---|
| Fresh heartbeat | 325 | **0** | **0**; before it was 481 of 2,031 |
| Fresh heartbeat, and no room for its own findings | 325 | **0** | **0**; before 483 of 2,031 |
| The same two, with a kill of one side at one of its steps | 4,993 | **0** | **0** |
| No fresh heartbeat | 5,465 | **0** | 2,031 |
| No fresh heartbeat, and no room | 5,465 | **0** | 2,037 |
| No fresh heartbeat, with a kill | 29,303 | 68 | 9,999 |

- **With a fresh heartbeat nothing is left.** A killed run can keep findings about a part, but its status is `running`, and that is right.
- **Without one, the moment stays that `FORMAT.md` now names:** the run stood still for more than 15 seconds, and its end begins just while an analysis saves. For good it needs a kill there too: of the analysis before its last look or before it removes its file, or of the run before it removes findings the second time. All 68 are at one of these three places.
- **Two real processes:** for 50 seconds one made 543 short runs with a NaN in the last step, and the other analyzed the newest one 1,500 times without a pause. **All 543 ended with `ok` and findings that name the NaN.**

## T18: an error after another forward pass

- An error after `optimizer.step()` and one more forward pass is now told of from the first step on. Before, a run of one or two steps said nothing and resumed with the wrong learning rate.
- A table of 18 lengths, four schedulers and four kinds of end is otherwise the same as before, letter for letter. What is still silent is `break` within two steps and Ctrl-C inside `scheduler.step()`, and the README says both. Output: [`trials.txt`](data/exp-0101/trials.txt).
- **500 random training loops** on both versions, the same ones: 495 give the same result and the same words. In the other five the new version warns although the result is right: they had one or two complete iterations and an error, which is what the repair chose.
- In 5 of the 500 the result is wrong and nothing is said, all after `break`; in 4 a missing step is made and the result is wrong. Both numbers are the same before and after, and the README names these cases.

## T19: `neuralsurgeon analyze` and a run that ends meanwhile

- The whole command was tried in every order too, with `--fail-on error`: 5,544 orders with a fresh heartbeat and 34,700 without. **None passes the run with a NaN without saying that it saw a part.** At `1c74c4f`, 118 of 3,025 did.
- If the run ends in between, the command analyzes it once more. It then exits with 1.
- A run that is only busy, or was killed, is now said to be so.
- **`exit 0` is still possible** while the run goes on (1,324 orders). The command then says "steps recorded so far", which is true. A script that looks at the exit status alone does not see that. It is as documented, and no fault.

## Limits

- One machine, small networks, no GPU.
- The orders were tried with threads of one process, and only the steps on `meta.json`, `live.json` and `findings.json` were ordered.
- A "killed" run still removes its heartbeat in these trials, because the kill is an exception. After a real `SIGKILL` the file stays until it is 15 seconds old, which leaves less room for the fault. The [harness](EXP-0100-neuralsurgeon-harness.md) kills for real.
- One case of my first script for T19 tested nothing: a function that it had replaced stayed in place. It was written again and run on both versions; the numbers here are from the second one.
- NeuralSurgeon's change, its tests and these trials were all made by AI agents. No separate AI review was made of the trials; I read the whole change myself.

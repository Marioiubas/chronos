---
title: "EXP-0098 — Does a finished NeuralSurgeon run keep only findings about all of it? (ADR-0073)"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# EXP-0098 — Does a finished NeuralSurgeon run keep only findings about all of it? (ADR-0073)

## Question

NeuralSurgeon repaired T15 and T16 of the [fifth request](neuralsurgeon-fifth-request.md). Do the repairs hold on Linux, and did they break anything?

**Answer: both hold, and nothing that was tried got worse.** In every order in which the end of a run and an analysis can take their steps, a finished run ends with findings about all of it, or none. The same search finds the fault in the commit before.

> **Corrected on 2026-12-28, after the first version was pushed.** The runs called "has a heartbeat" had none, because my script wrote the wrong file. That part was run again, and the result for finished runs is the same. But two statements were wrong: that what is left needs a run that was busy for 15 seconds, and that no request is needed. The new results are in [the correction](#correction) and count; the table and the last point of T15 are kept as they were written.

## Kinds of result

Implementation tests: NeuralSurgeon's own suite, and trials on the real program. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Before | `c19281ca7ad43236bfa97be2be31da99d7f9ee3ec62efe89041ec373f22e0623` ([EXP-0097](EXP-0097-neuralsurgeon-early-end-linux.md)) |
| Tested | `1c74c4f7d6024c1297a49c81cb1db77612b20c1a022ec23918d7931c6322f0af`, `main` after [pull request 14](https://github.com/Marioiubas/NeuralSurgeon/pull/14). The same files as its last commit, `dcdc5d5` |
| Machine | Linux x86_64 container, 4 cores, no GPU. Python 3.13 with torch 2.16.0 (CPU); Python 3.10 with torch 2.1.2 |

## NeuralSurgeon's own checks, run here

| Check | Result |
|---|---|
| The whole suite, torch 2.16 | 501 passed, 0 failed, 3 skipped |
| The whole suite except `test_integrations`, torch 2.1 | 445 passed, 0 failed, 30 skipped |
| ruff, its format check, mypy | clean |
| The bug zoo | 35 of 35; with torch 2.1, 32 of 32 and 3 skipped |
| The test of the fifth request, as it was sent | passes; it failed before |

The owner reported that NeuralSurgeon's CI is green on `1c74c4f`. This session has no access to it and did not see it.

## T15: the end of a run overtakes an analysis

`analyze` no longer saves findings of a run that is going on. A run without a heartbeat for 15 seconds may have been killed, and then its findings must be saved. But it may be only busy. So `analyze` looks at the status again after it wrote; if the run has ended, it removes the file and starts again.

Luck finds such a gap seldom. Here the two sides ran as threads that were let go one step at a time, and **every order was tried**. The steps are the looks at and changes of `meta.json`, `live.json` and `findings.json`. The run has a NaN in its last step. Output: [`orders.txt`](data/exp-0098/orders.txt).

| Orders that end with status `ok` and findings that leave out the NaN | `c19281c` | `1c74c4f` |
|---|---|---|
| The run has a heartbeat | 4 of 59 | **0 of 2,060** |
| The same, and its own findings find no room | 12 of 59 | **0 of 2,075** |
| No heartbeat | not run | **0 of 899** |
| No heartbeat, and no room | 9 of 37 | **0 of 899** |

- **Two real processes,** an analysis without a pause for 50 s: 0 of 569 runs. Before, it was 9 of 379. Output: [`trials.txt`](data/exp-0098/trials.txt).
- **Killed runs** keep their findings, as `FORMAT.md` says: of six killed trainings, `analyze` told of the NaN at once each time, and saved it after 16 seconds.
- **What is left needs three things at once:** the run was busy for more than 15 seconds, it ends just after the analysis wrote, and the analysis is killed before it looks again and removes the file. Then the file of a part stays, in 90 of the 7,804 orders that were tried with a kill. The documents do not say so. It is too rare to ask for a repair.

## T16: runs that were not analyzed

Four runs: good, bad, bad without an analysis, and bad without room for the findings.

- The run list in the browser, `App.runs`, `ls` and the MCP tool's list all say that the last two were not analyzed. The browser showed "not analyzed" where the green tick had been.
- Opening one of them in the UI, and `get_findings` and `run_overview`, run the detectors and tell of the NaN.
- While runs ended without a pause, the list was read 14,364 times and `ls` more than 14,000 times. No read failed on a file of findings that was just being removed.

## The older repairs

- **T13:** 896 more random loops. After `stop`, `max_steps` and errors, 0 of 621 resumed runs were wrong without a warning; after `break`, 2 of 141, as the README says.
- **Several optimizers:** 168 more random loops. Recording never changed a training, and nothing was wrong without a warning.

## Correction

**The mistake.** The script was to give the run a fresh heartbeat, `control/live.json`, and wrote `meta.json` instead. So all of the first table is about runs without a heartbeat. I found it while building the model, because the model and the table did not agree. The corrected script also counts what a reader can find for a while, which the first one did not look at. Output: [`orders-corrected.txt`](data/exp-0098/orders-corrected.txt).

| `1c74c4f` | Orders | End with `ok` and findings of a part | Have both for a while |
|---|---|---|---|
| Heartbeat | 2,031 | **0** | 481 |
| Heartbeat, and no room for its own findings | 2,031 | **0** | 483 |
| No heartbeat | 4,226 | **0** | 1,295 |
| No heartbeat, and no room | 4,226 | **0** | 1,295 |

The control, `c19281c`, ends with a part in 5, 15, 5 and 15 of 88 orders.

**What is left does not need a busy run.** A run removes its heartbeat at the start of `close()`, and writes its last `meta.json` later. An analysis that looks in between takes the run for a dead one and saves what it found.

- **For a moment,** the last `meta.json` says `ok` and the findings of a part are still there. Then the run removes them.
- **For good,** if one of the two is killed in that moment: 165 of 23,435 orders with a kill. The run is killed before it removes the file, or the analysis before it looks again or removes its own.
- **How long:** 1.3 ms without a heartbeat before the last `meta.json`, and 0.02 ms from there to the end of `close()` (medians of 150 small runs). So it is rare, and no two real processes have shown it here.
- **A small change closes it for a run with a heartbeat:** remove the heartbeat last. See [T17](neuralsurgeon-sixth-request.md).

## Limits

One machine, small networks, no GPU. The orders were tried with threads of one process, and only the steps on those three files were ordered; a write and its rename count as one step. NeuralSurgeon's change, its tests and these trials were all made by AI agents. **No separate AI review was made**; I read the whole change myself.

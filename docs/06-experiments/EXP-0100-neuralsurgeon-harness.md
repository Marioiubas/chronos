---
title: "EXP-0100 — Does the real NeuralSurgeon do what its models say, for faults that are known? (ADR-0073, N2)"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# EXP-0100 — Does the real NeuralSurgeon do what its models say, for faults that are known? (ADR-0073, N2)

## Question

The three models of NeuralSurgeon ([EXP-0096](EXP-0096-neuralsurgeon-run-record-model.md), [EXP-0099](EXP-0099-neuralsurgeon-settled-model.md)) say what 39 scenarios give. N2 asks for a harness that does the same to real training processes. Does it give the same results, and does it notice if a fault lands on another step?

## Answer

**Yes, on two machines: here and in Linux CI.** On each, all 318 runs, each known scenario three times at each commit, gave what the models say. Each run repeated its steps exactly. T1 and T3 to T5, which N2 asks for, came true at the commit where they were found, and T6 as well.

**It notices a misplaced fault,** after an [AI review](ai-review-neuralsurgeon-harness.md) showed that the first version did not always.

**So N2 is done.** The two machines agree with each other as well: the same outcome, failed checks, exit statuses and order of steps in all 318.

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | The predictions: what the models give |
| Implementation tests | Every run of the harness, on one host each |

Nothing here is an observation of production. **All 39 results were known before, so none of this is a discovery.**

## Versions

| Item | Value |
|---|---|
| NeuralSurgeon, research pins | `6f4e202382d7b98fb6249fb90953b52b5bff42d5471436ad369a3bf9d4aab941`, `de4f3687d6dcc5035ac9fdf4fbbe1f4e749a066bc4fac85b3dbc1972eff77eb4`, `1c74c4f7d6024c1297a49c81cb1db77612b20c1a022ec23918d7931c6322f0af` |
| The harness | NeuralSurgeon branch `claude/chronos-run-harness`, `d4fa151f54449cae50f253e94a033e752178367b3d83c35e4b256cc0cbf4d907` (later commits change its README only), draft pull request [Marioiubas/NeuralSurgeon#16](https://github.com/Marioiubas/NeuralSurgeon/pull/16) |
| Models | Chronos `d715fd10cee0fcf130628731017f861e62e9d62b`, the three of EXP-0099, unchanged |
| Machines | This container: Linux x86_64, 4 cores, Python 3.13.18, torch 2.16.0+cpu. [CI](https://github.com/Marioiubas/NeuralSurgeon/actions/runs/52281682379): GitHub's Linux x86_64, Python 3.13.18, torch 2.16.0+cpu, harness at `78c55f1b64c41dd379c455cfd3fb32687f5e992e18e0bdfbe7cdc22dc5d220ae` |

The pins accept nothing. The Alpha 001 pin of NeuralSurgeon is not touched.

## How a fault gets to its step

- **Each thread asks before each step.** A small library, loaded with `LD_PRELOAD`, does that for files. Python's `sys.monitoring` does it for the steps that touch no file. NeuralSurgeon's functions are not replaced.
- **One thread runs at a time,** in the order of the model's clock. So a run repeats exactly, and it is an order that the operating system could have chosen.
- **A second part looks the place up again,** from other evidence: the words the thread asked with, the log of calls, the files on the disk, the step the training had reached, and the exit status. If they do not agree with the scenario, the run does not count.
- **Recording must not change a training.** Each run is compared with the same training without NeuralSurgeon, bit for bit.

## Results

### The known scenarios

The same numbers here and in CI:

| | `6f4e202` | `de4f368` | `1c74c4f` |
|---|---|---|---|
| Known scenarios | 35 | 34 | 37 |
| Runs, three of each | 105 | 102 | 111 |
| Runs that count | 105 | 102 | 111 |
| `chronos compare` with the prediction: agrees | 105 | 102 | 111 |
| Scenarios in which a check fails, as predicted | 25 | 9 | 5 |

The failures at `6f4e202` are T1, T3 to T6 and what the models added since. At `de4f368` they are T13, T14 and T18, at `1c74c4f` T17 and T18. The control scenarios break no check at any of the three.

| Fault N2 asks for | Scenario at `6f4e202` | Checks that fail |
|---|---|---|
| T1, the old learning rate | `t1-cosine`, `t1-lambda`, `t1-step` | `n2` |
| T3, a disk without room | `t3-gap`, `t3-hidden-fault` | `n4`, `n5` |
| T4, two runs of one name | `t4-same-name`, `t4-same-name-later` | `n1`, `n4`, `n5`, `n6` |
| T5, two registrations at once | `t5-digests-known` | `n7` |

**Eleven of the 117 pairs of scenario and commit are left out.** Six name a step that the older commit does not have, in four a fault cannot strike, and one is the first difference below.

### The harness's own check

It puts faults one step too early, one too late and on the wrong side, uses coordinators that misbehave on purpose, and alters each piece of evidence. Each case must be noticed. Here and in CI:

| `6f4e202` | `de4f368` | `1c74c4f` |
|---|---|---|
| 157 of 157 | 45 of 45 | 85 of 85 |

### Scenarios of the reviewer

Twelve at `1c74c4f`, one run each: all count and agree with the model. They served the review, and are no part of a campaign.

### NeuralSurgeon's own tests

`ruff` and `mypy` are clean. `pytest`: 497 passed, 3 skipped, 4 failed, because the command had a relative path in `PYTHONPATH`; with the full path the two files of these four pass. `neuralsurgeon zoo`: 35 of 35. In CI all eight jobs of NeuralSurgeon pass, on Python 3.10 to 3.13.

## What was wrong on the way

- **One run in three was different, once.** `killed-while-two-train` at `6f4e202` left a damaged snapshot in its third run. The order of steps was the same. A snapshot also holds the state of Python's and numpy's random generators, and the training script had seeded only torch's. So the file's length changed by 64 bytes from run to run. Two trainings that write one temporary file leave a damaged one if the shorter comes last. **The damage is real, and is T4,** which is repaired. That it came by chance was the harness's error (kind 2 of ADR-0052 §7). Now all three are seeded. The run is kept: [`unseeded-run.json`](data/exp-0100/unseeded-run.json).
- **A kill "after" a step could come before the step was done,** and the run counted. This is what N2 says would show it wrong. The review found it with a scenario of its own; none of the 39 has such a fault, and the kills at every step that N3 plans would have. Repaired.
- **`build.sh` could keep one commit's source under another's name.** The review found that too. It refuses now.

The [AI review](ai-review-neuralsurgeon-harness.md) has all findings and answers.

## Where model and program differ

| | Difference | Kind |
|---|---|---|
| 1 | `t18-late-error` at `6f4e202`: the real run ends the step that was cut short when it closes, and saves one snapshot more. The scenario is for `1c74c4f`, and the model of the oldest commit does not know this | 1, a limit of that model. It stays as published, and the scenario is left out at that commit |
| 2 | On a full disk the real program writes `tensors.json` first and stops there. The model has `meta.json` first. The outcome is the same, a few ticks apart | 1, too small to matter for a check |
| 3 | At `6f4e202` a heartbeat that finds a full disk ends the training. That model has no heartbeat | 1. The harness makes a tick a millisecond there, so that only the first is due (corrected 2026-12-29: this said that none is due). In the known scenarios the disk is not full then. NeuralSurgeon has repaired it since |

## Limits

Two hosts, both Linux on x86-64, one order of threads for each scenario, a CPU, and one process for each training. A power failure is not tried. `meta.json` holds a measured time, so its length still varies; no known scenario depends on it. The harness's README has the rest.

## Raw evidence

- [`results.csv`](data/exp-0100/results.csv): every run with its outcome, failed checks, exit statuses, the exit status of `chronos compare`, and the digest of its observation.
- [`ci-results.csv`](data/exp-0100/ci-results.csv): the same for the runs in CI.
- [`observations/`](data/exp-0100/observations): the first run of each scenario at each commit.
- [`check-found.txt`](data/exp-0100/check-found.txt), [`check-repaired.txt`](data/exp-0100/check-repaired.txt), [`check-settled.txt`](data/exp-0100/check-settled.txt): the harness's own check. In CI: [`ci-check-found.txt`](data/exp-0100/ci-check-found.txt), [`ci-check-repaired.txt`](data/exp-0100/ci-check-repaired.txt), [`ci-check-settled.txt`](data/exp-0100/ci-check-settled.txt).

The run directories, 64 MB for each commit, are not in the repository. CI keeps its own, with the logs and exit status of every process, [as three artifacts](https://github.com/Marioiubas/NeuralSurgeon/actions/runs/52281682379) until 2027-01-27.

```sh
tests/chronos-run/build.sh 1c74c4f7d6024c1297a49c81cb1db77612b20c1a022ec23918d7931c6322f0af build
python tests/chronos-run/harness.py build runs --known --runs 3
python tests/chronos-run/check_harness.py build check
```

## AI assistance

Claude Code wrote the harness, the models and this record. Another agent made the review.

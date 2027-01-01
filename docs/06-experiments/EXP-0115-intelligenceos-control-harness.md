---
title: "EXP-0115 — Does the real IntelligenceOS decide as the model says, when its steps cross and its ledger fails? (ADR-0076, W2)"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# EXP-0115 — Does the real IntelligenceOS decide as the model says, when its steps cross and its ledger fails? (ADR-0076, W2)

> **Later the same day:** the review of W3 found mistakes in this harness that its 68 scenarios had not shown. `857546f` and `5d3a7ea` correct them, with 76 scenarios and 98 damaged copies ([EXP-0117](EXP-0117-intelligenceos-control-predictions.md)). This record stays as it was for `675ed8e`.

## Question

[ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) asks for a harness in IntelligenceOS: a tool that runs the **real** program and puts a fault at a named read or write of the ledger. It is done when it reproduces W1's scenarios in Linux CI, and when a list of damaged copies of the program, one for each safeguard, is caught. It is shown wrong if a fault lands on another read or write than the one named and the harness does not notice.

**Answer: yes, in every scenario that it has. It took two looks of an AI reviewer to get there.**

- **All 1,360 runs agree with the model of [EXP-0114](EXP-0114-intelligenceos-control-model.md):** 68 scenarios, two commits, 10 runs each.
- **T1 to T10 show on the real program before the repair (`209ae9f`), and none of them after it (`f9a021b`).** What is left there is known from W1: `w1`, `w13` and `w18`, in one scenario each.
- **97 copies of the program have one safeguard taken out. 93 are caught.** The other four cannot be told from the whole program, because something else gives the same protection.
- **One scenario outside this set shows an error of the model,** see below.

The harness is the draft pull request [Marioiubas/intelligenceos#23](https://github.com/Marioiubas/intelligenceos/pull/23). It changes nothing in `src/`.

## Kinds of result

| Kind | What it is here |
|---|---|
| Implementation tests | Every run of the harness: IntelligenceOS's own program on one Linux machine |
| Simulated results | The predictions that the runs are compared with |

Nothing here is an observation of production, and no gate of IntelligenceOS may count it. The model server and `codeproof` are stand-ins. **None of these results is a discovery:** each was predicted by a model that W1 had compared with the real program already.

## Versions

| Item | Value |
|---|---|
| IntelligenceOS | `209ae9fa5ff3c442b82ed1c0ed72d6d4bc505f85d23f33e1a994f5f63a733af0` and `f9a021bb3a5efcef585e1a9a177a56fe3512d435c8e86ddb14c83637aa9f9498`, unmodified |
| Those are | Research pins: they accept nothing |
| Harness | `675ed8ec017c9936566a22450234ebf675c765a005fb13223b77a175fa8c8dc7`, folder `harness/fault-schedule/`, built from a clean tree |
| Predictions | `intelos-control-209ae9f` and `intelos-control-f9a021b`, one seed: nothing in them is drawn |
| Chronos | `ca92e7b` for the predictions and the comparison |
| Machine | Linux x86_64 container, 4 cores, Rust 1.97.0, Python 3.13 (one pass with 3.12) |

## How it works

- **The program asks before each step.** A small library is loaded into it before it starts. Each thread waits until it may open a file, lock the ledger, or send something. SQLite reports the text of each statement by itself. One step takes one tick, as in the model.
- **A fault is real.** A kill is a SIGKILL. A ledger that cannot be written answers "no space left", and one that cannot be read answers with an input/output error.
- **The five seconds of the gateway's refresh cost no time.** The ADR asked how W2 would handle them without a change to the program: the program gets its clock from the harness, which says that five seconds have passed.
- **A witness looks a second time.** The place is found by the text of SQL statements. The witness does not read them. It looks at files, locks, and what was sent and answered. If the two do not agree, the run does not count.
- **18 checks** are read from the log and the ledger, each with one rule. They are those of the model, written anew.
- **The stand-ins and the workspace never learn of a fault.** They are made from the commands alone.

## Results

[`runs.csv`](data/exp-0115/runs.csv) has every scenario, [`observations/`](data/exp-0115/observations/) every run, and [`predictions/`](data/exp-0115/predictions/) what was predicted.

| | `209ae9f` | `f9a021b` |
|---|---|---|
| Runs | 680 | 680 |
| As predicted | 680 | 680 |
| Runs that say nothing | 0 | 0 |
| Verdicts that agree | 11,070 | 10,550 |
| of them a failure that was predicted | 360 | 30 |
| Discrepancies | **0** | **0** |
| Not observable | 0 | 0 |
| Not exercised | 7,290 | 7,810 |

29 of the 68 scenarios are those of W1. **39 are new** ([`scenarios/`](data/exp-0115/scenarios/)), because the 29 left many safeguards untouched. The unchanged model predicted each of them before it ran. **W3 must treat all 68 as known.**

One of the 39 was written twice. Its first form said "the wrong binding" where the real thing was a missing file, and the two do not mean the same at `209ae9f`. That was an error of the harness, and the new form was predicted again before it ran.

**On GitHub:** the workflow of the pull request ([run 53136943868](https://github.com/Marioiubas/intelligenceos/actions/runs/53136943868)) does the same with three runs of each scenario, the self-check at both commits, and the damaged copies. **All its five jobs are green** at `675ed8e` (2027-01-01), which meets the ADR's condition "in Linux CI". So are the two runs of IntelligenceOS's own tests.

## Does the harness notice its own mistakes?

It has a self-check, which also runs in CI ([`209ae9f`](data/exp-0115/self-check-209ae9f.txt), [`f9a021b`](data/exp-0115/self-check-f9a021b.txt)).

| | `209ae9f` | `f9a021b` |
|---|---|---|
| A pause and a kill at every place of every command: confirmed | 5,106 | 5,458 |
| The same logs, with the fault said to be elsewhere: objected to | 24,448 of 24,448 | 29,886 of 29,886 |
| A fault really put elsewhere: objected to | 216 | 268 |
| The same, but it did not strike, and the run says so | 65 | 109 |
| The same, and nothing that can be seen is different (printed) | 19 | 19 |
| A record's time or a failure changed in a right log: objected to | 6,245 | 6,558 |

## Does it notice when a safeguard is gone?

[`damaged.csv`](data/exp-0115/damaged.csv) has all 97 copies of `f9a021b`.

| | Copies |
|---|---|
| A check fails | 73 |
| No check fails, but a command ends otherwise than predicted | 20 |
| Cannot be told from the whole program; the harness names the reason | 4 |

**The ADR asks for a copy for each safeguard, or that W2 names it.** These have none, and no scenario tries them:

- **The ledger:** the triggers against changes, a chain that is broken from the start, a newer version, a time that is no time.
- **Data:** the pinned digest of a dataset, an empty dataset, a file of weights compared with its pin, training data that overlaps with the evaluation, requests that fail in an evaluation.
- **Training:** that a run is bound to its data, and a run that NeuralSurgeon did not see to its end or did not analyse.
- **Evidence of other tools:** what `codeproof` is given for its check, and each single rule of the contract for simulations.
- **Policies and requests:** signatures, unknown fields, classes of data, locations, unknown names, and **that no record holds the content of a request**.
- **Services:** tokens, limits, streaming, health pages, a model server that fails, two gateways at once, and five commands that this campaign is not about.

The README of the harness has the whole list. **W3 cannot say anything about them.**

## What the model got wrong

[`held-before-the-write/`](data/exp-0115/held-before-the-write/) has the scenario, the predictions and the runs. An evaluation is held for 20 seconds just before its record is written. The policy allows evidence of 30 seconds, and a deployment comes later.

| | Predicted | Real, 10 of 10 at both commits |
|---|---|---|
| The deployment | Recorded | Refused: the evaluation is too old |

**The model is wrong, and the program is right to be careful:** it takes the time of a record before it waits for its turn to write, the model when it writes. This is kind 1 of [ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) §7. The models of W1 stay as recorded. Corrected ones get the suffix `+m2`, and W3 needs them first, or it would predict this wrongly again.

The ledger also keeps whole seconds only. So real evidence can be too old up to nine ticks before it is for the model. W1's limits say that already.

## Review

A separate AI agent that wrote neither side, nor the posture groups, looked at it twice ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). First it found 16 weak points, four of them serious. The second look found that 15 were answered, some smaller mistakes, and more safeguards that nothing held. All are corrected or named. It has not seen the last corrections. [Findings and answers](ai-review-intelligenceos-harness.md).

## What differs from the ADR

- **The harness is Python and C.** The ADR did not name a language. Chronos still has no dependency and starts no process.
- **39 new scenarios.** The ADR asked only for those of W1.

## Limits

- **One machine, one step at a time.** What needs real parallel work cannot show here.
- **The library has to be believed.** The driver and the witness both rest on what it reports.
- **A ledger that cannot be read is harder here than on most failing disks,** because SQLite also has to forget what it has in memory. `w12` at `209ae9f` fails only then.
- **The predictions come from a model that was written from the source,** and the checks of the harness were written by the author of the model. A shared misunderstanding would show in neither.
- **For one scenario the model is told something else than what happens:** it sees one more model in the configuration, while here the providers, the tasks, the policy and the gateway change. For both it is a configuration that nobody approved.
- **Finite runs are evidence, not proof.**

## Repeat it

```sh
H=harness/fault-schedule
$H/build.sh f9a021b /tmp/fs
python3 $H/harness.py run --build /tmp/fs --out /tmp/fs-runs --runs 10 --known $H/known.json $H/scenarios/*.json
python3 $H/harness.py check --build /tmp/fs --out /tmp/fs-check $H/scenarios/*.json
python3 $H/damaged.py --build /tmp/fs --out /tmp/fs-damaged $H/scenarios/*.json
```

This is in a clone of IntelligenceOS at the harness's commit. Then `chronos predict` and `chronos compare` for each file in `/tmp/fs-runs/observations`.

## AI assistance

Claude Code wrote the harness and this record, and ran everything. The owner decided to build it and to open the pull request. The student should be able to say why the witness does not read the SQL that the driver reads, and why a damaged copy that nobody notices says more about the tests than about the program.

---
title: "EXP-0099 — Does a model of NeuralSurgeon's repaired main keep its promises? (ADR-0073, N1)"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# EXP-0099 — Does a model of NeuralSurgeon's repaired main keep its promises? (ADR-0073, N1)

## Question

NeuralSurgeon repaired T13 to T16, and the owner merged it. [EXP-0096](EXP-0096-neuralsurgeon-run-record-model.md) has models of two older commits, which stay as they are. So the repaired commit gets a model of its own. Does it do what the real program does, and does it keep its promises?

**Answer: it does what the real program did in everything that was compared, and it keeps its promises except in two rare cases.** Both are in the real program too:

- **T17: findings about a part of a run can stay beside `ok`** (`n5`). It takes a kill within a moment of about a millisecond at the end of a run.
- **T18: a training can go on with the wrong learning rate, in silence** (`n2`). It takes an error within the first two iterations and after another forward pass, or Ctrl-C at one exact place.

A third fault, **T19**, is in the command line, which is not modelled: `neuralsurgeon analyze` can say "no problems found" about a run with a NaN. All three are in the [sixth request](neuralsurgeon-sixth-request.md). None has to be repaired before N2.

With the last version, `cargo test --release` ran 1,017 tests without a failure, and the regression corpus gave what is recorded.

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | Everything about the models |
| Implementation tests | 333 trainings that were left early, the orders of [EXP-0098](EXP-0098-neuralsurgeon-findings-file-linux.md#correction), and the command line, by hand on the real program |

Neither is campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| `neuralsurgeon-run-1c74c4f` | `1c74c4f7d6024c1297a49c81cb1db77612b20c1a022ec23918d7931c6322f0af`, `main` on 2026-12-28, after its pull request 14 |
| That is | A research pin: it accepts nothing. The Alpha 001 pin is not touched |
| Chronos | `d715fd10cee0fcf130628731017f861e62e9d62b`, clean tree, Rust 1.97.0 |
| Machine | Linux x86_64 container, 4 cores; torch 2.16.0+cpu for the real program |

## What is new in this model

- **A loop can be left in six ways:** `stop`, `max_steps`, an error, `break`, an error after another forward pass, and Ctrl-C within `scheduler.step()`. The program sees the first three. For `break` and the later error it can only guess, and the last looks finished.
- **A scheduler step that is missing** is made at the resume, or a warning says that nothing tells.
- **A run has a heartbeat.** An analysis of a run with a fresh one is told and not saved. Otherwise it looks three times whether the run has ended, and starts again if so.
- **The end of a run** goes in the order of the source: the heartbeat, the last numbers, `tensors.json`, the first removal of findings, the last `meta.json`, the second removal, its own findings.

**Two checks ask more precisely than for the older models.** `n2` lets only the learning rate differ, by the calls that were missing, and only after that warning or where the README says that nothing is said (`break` within two steps). It also fails if a missing step is made and not said, because the user would make it again. `n5` is a promise now, because `FORMAT.md` says it: next to `ok` or `error`, findings are about the whole run.

## Results

### Trainings that are left early

Twenty steps, a snapshot at each, left after step 0, 1, 2 and so on, then resumed. One sign for each step. The model gave the same sign as the real program in all 333.

| Left by | No schedule | Cosine, warm-up | StepLR(5) |
|---|---|---|---|
| `stop`, `max_steps`, an error | Exact | `??mmmmmmmmmmmmmmmm` | The same |
| `break` | Not tried | `XX??????????` | The same |
| An error after another forward pass | Not tried | `XX??????????` | The same |
| Ctrl-C within `scheduler.step()` | Not tried | `XXXXXXXXXXXX` | `....X....X..` |

`m`: exact, and it says that it made the missing step. `?`: wrong rate, and it warns. `X`: **wrong rate, in silence**. `.`: exact. Output: [`early-end.txt`](data/exp-0099/early-end.txt), [`silent-ends.txt`](data/exp-0099/silent-ends.txt).

The README tells users about `break`. It does not mention the other two. They are T18. For the later error the check also fails at `?` after three steps or more: the README promises that the missing step is made after an error, and the program only warns.

### Faults at every step

| | Runs | Fail |
|---|---|---|
| A training, judged, resumed, and resumed again; killed at any step; three schedules | 619 | none |
| The same; the disk full from any write, until any other or for good | 402 | none |
| Two trainings of one name; the first killed at any step | 209 | none |
| The same; the first paused at any step, for nine lengths | 945 | none |
| Two registrations, in four forms; killed, paused, or no room | 936 | none |
| An analysis that the end of the run overtakes, in every order tried, without a kill | 2,203 | none |

**With a kill during such an analysis there are three places that leave findings of a part,** out of 1,414 runs. They are the same three as in the real program: the run before its second removal, the analysis before its third look, and the analysis before its own removal. The scenarios `n5-analysis-killed` and `n5-run-killed` show two of them. `n5-read-in-between` shows that a reader can find such findings for a moment, with no fault at all.

### The search

One million drawn schedules, two or three programs, up to six commands and three faults.

| | Schedules | Result |
|---|---|---|
| Neither an unseen way to leave a scheduled training, nor an analysis with a kill or a reader | 707,480 | No check fails |
| The others | 292,520 | `n2` fails in 2,147. Nothing else fails |

- **`n2` fails only where a scheduled training is left by a late error or by Ctrl-C.** The test asserts it.
- **`n5` was asked in 634,570 schedules and never failed.** So drawing at random does not find the three places above. A test that kills at every step does.
- **`n3` was really tried in 4,247.**

It ran in four parts; the others start at 2250000, 2500000 and 2750000.

```sh
CHRONOS_FROM=2000000 CHRONOS_DRAWS=250000 cargo test --release --lib no_drawn_schedule_breaks_the_settled -- --nocapture
```

### The two older models did not change

60,066 schedules, 60,000 of them drawn, ran before and after this work. Traces and reports are the same, byte for byte. [`results.csv`](data/exp-0099/results.csv) has all 39 scenarios under the three models (three have a fault at a step that the older commits do not have), and [`runs/`](data/exp-0099/runs/) the seven new ones with their traces.

### Can the tests see a wrong model?

The reviewer's first look found ten errors that no test noticed, and its second look two. After the corrections they were tried again, with three more from the second look and 14 others. (R) marks the reviewer's.

| Error put into the model or the checker | Tests that fail, of 44 |
|---|---|
| A live run's analysis is saved anyway (R) | 1 |
| Heartbeat age 3 (R) | 1 |
| Heartbeat age 40 (R) | 2 |
| No first heartbeat (R) | 1 |
| No heartbeat at steps (R) | 1 |
| Heartbeat written on a full disk (R) | 1 |
| Heartbeat removed before the state file (R) | 1 |
| No removal before the last meta.json (R) | 2 |
| Removal also at the second look (R) | 1 |
| Random numbers lost after the warning (R) | 4 |
| Exit code of an error run without room | 1 |
| No removal after the last meta.json | 4 |
| One step before is enough to tell | 3 |
| Always: nothing tells | 5 |
| A break is never told | 2 |
| An interrupt is taken for a missing step | 1 |
| max_steps only at its own step | 1 |
| tensors.json after the removal | 2 |
| n2 excuses everything after the warning | 1 |
| n2 does not ask whether the warning was needed | 2 |
| n2 excuses a late error like a break | 3 |
| n5 asks only next to ok | 2 |
| n5 asks only of empty findings | 2 |
| n5 forgets steps never recorded | 4 |
| The rate starts anew after the warning (R) | 4 |
| The step is made and not said (R) | 4 |
| n2 excuses older snapshots after a break (R) | 1 |
| n2 takes a late error for a break when it was warned (R) | 2 |
| n5 takes any finding for lost steps (R) | 1 |

Between the two looks, four of them still passed: the heartbeat on a full disk, the removal at the second look, and the two about what `n5` asks. Better tests were written, and this table is from the last version. These builds were less optimized than the released one.

### The command line (T19)

On the real program, with the end of the run placed by a replaced function: [`command-line.txt`](data/exp-0099/command-line.txt).

- **The run ends between the analysis and the look at the heartbeat:** "no problems found", exit code 0 with `--fail-on warning`. Asked again a moment later: exit code 1. The saved findings were right.
- **A run without a step for 15 seconds:** "no problems found", and not a word that this is about a part.

## Review

An AI agent that wrote neither side reviewed the model twice ([findings and answers](ai-review-neuralsurgeon-settled-model.md)). Its first look found that three ways to leave a loop were missing, and that ten errors in the model would have passed the tests. Its second look found five cases in which the corrected checks were still silent. All of it is corrected; the last corrections were not reviewed again.

## Limits

- **Whoever wrote the model knew the trials.** Agreement shows that the rules suffice, not that they were predicted.
- **The two older models stop at `max_steps` only at that very step.** In the source of all three commits it also ends a training that was resumed after it. Those models are published and stay as they are.
- **After a late error the real `meta.json` counts one step more** than was trained. The model does not.
- **How likely T17 to T19 are in use is not known.** T17 was seen only when the steps were let go one at a time.
- **Not modelled:** `control=False`, `analyze=False`, what the command line prints, a scheduler that steps once per epoch, more than one scheduler, several optimizers, gradient scalers, distributed training.
- **A heartbeat's age is counted in ticks,** and 15 ticks stand for 15 seconds. That is an order and no length of time.
- Kills in the real program were raised as exceptions or placed by replaced functions. macOS and Windows were not tried.

## AI assistance

Claude wrote the model, the checks, the trials and this record. Another session wrote NeuralSurgeon's repair. The student should be able to explain why a run that removes its heartbeat first looks dead for a moment, why a kill at every step finds what a million random schedules do not, and why the program cannot tell a `break` from a finished loop.

---
title: "EXP-0117 — What should IntelligenceOS decide in fault schedules nobody has tried? (ADR-0076, W3)"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# EXP-0117 — What should IntelligenceOS decide in fault schedules nobody has tried? (ADR-0076, W3)

## Question

[W2](EXP-0115-intelligenceos-control-harness.md) showed that the harness repeats what was known. A test of the *model* needs schedules that nobody has run, and predictions that nobody can change afterwards. Which schedules are these, and what does the model say of each?

**Answer:** 617 scenarios with 1,204 predictions, committed before any of them ran on the real program.

- **At the repaired commit, `f9a021b`, 571 of 617 should fail no check.** The other 46 fail `w1`, `w13` or `w18`, each in a way that was known. If anything else fails, the model is wrong or IntelligenceOS has a fault that nobody knows.
- **At the older commit, `209ae9f`, 243 of 587 should fail a check.** Each failure has a known cause: T1 to T10, the gap in `w1`, or something that the documents leave open.
- **So no new fault is predicted.** New are the schedules: three programs at once at every pair of steps, faults that begin and end while the gateway runs, a clock that moves between two steps, and chains longer than three.

**This is the third version, and none has run.** An AI review expected about a quarter of the first predictions not to come out, because the harness had mistakes and so had the model. Both were corrected, and the scenarios chosen anew. Of the second version the same reviewer expected every prediction to come out, but four scenarios were not new, and those were replaced ([what changed](#what-was-changed-before-any-run), [review and answers](ai-review-intelligenceos-predictions.md)).

**These are simulated results.** They say nothing about the real program until W4 runs them.

## Setup

| Item | Value |
|---|---|
| Models | `intelos-control-209ae9f+m3` and `intelos-control-f9a021b+m3`, third revision of [EXP-0114](EXP-0114-intelligenceos-control-model.md)'s |
| Harness for W4 | IntelligenceOS `5d3a7eae13e5476dc5bb687b55e172185e6f309d71a74c53d76ece64584fb5cb`, the draft [pull request 23](https://github.com/Marioiubas/intelligenceos/pull/23) |
| Machine | Linux x86_64 container, 4 cores, Rust 1.97.0 |

```sh
chronos explore docs/06-experiments/data/exp-0117/spaces/intelos-three-deploy-deploy-fail.json OUT
cargo test --release --test intelos_campaign        # in rust/
chronos predict rust/differential/intelos-control/NAME.json OUT runs=10 model=intelos-control-f9a021b+m3
```

## The corrected models

The review compared the second revision with real runs and found five errors. Each has a test now.

1. Requests that wait for the control API are served in the order in which they came. The model let the last one in first.
2. Where the bound inputs are looked at, each evaluation is read from the ledger once more. So an unreadable ledger matters there.
3. A command that cannot read its policy or training run refuses, and does not end with an error.
4. NeuralSurgeon writes a record of its own for each training run. A later run does not replace it, so a gate goes on failing after a failed training that was done again.
5. A rollback that names a deployment looks it up when it starts.

**Then the corrected models met schedules that no correction was made from.** 516 were drawn from the same spaces, none of them in the campaign, and ran on the real program: 482 times at `209ae9f` and 516 times at `f9a021b`. **All 998 ended as the models say**, in outcome, checks and number of records ([answers](data/exp-0117/real-answers-neighbours.jsonl)). They also agree with the 2,883 comparable runs of the review, which the corrections were made from.

The older answers of EXP-0114 and [EXP-0116](EXP-0116-intelligenceos-record-times.md) still agree, except 66 that cannot be asked about point 4: the scripts of that time told NeuralSurgeon that every run had ended well.

## The search

89 spaces in 13 groups. The search runs at `f9a021b`.

| Group | Schedules of faults that are possible | Tried | Runs | Runs that fail a check | Scenarios taken |
|---|---|---|---|---|---|
| Three programs at once | 3,273 | all | 3,273 | 3 | 70 |
| Chains of deploy, promote and rollback | 110,987 | 9,600 | 9,600 | 0 | 48 |
| The same with a fine-tune | 77,551 | 4,800 | 4,800 | 0 | 37 |
| Gates and simulations | 1,879,174 | 11,000 | 11,000 | 0 | 65 |
| Gates in time | 20,920,367 | 5,500 | 10,986 | 51 | 53 |
| A clock that moves | 4,958,620 | 6,400 | 19,200 | 1,313 | 55 |
| A ledger that fails for a while | 1,760,125 | 21,000 | 12,135 | 0 | 26 |
| A ledger that fails for a moment | 4,364,383 | 8,000 | 7,792 | 0 | 45 |
| The gateway while evidence changes | 2,599,435 | 10,000 | 20,000 | 0 | 39 |
| The control API | 12,489 | 8,000 | 8,000 | 0 | 27 |
| One rule at a time | 50,398 | 12,800 | 12,800 | 95 | 111 |
| At a limit, and a tick beside it | 48,378 | 6,101 | 6,101 | 559 | 21 |
| **No placed fault** | none | none | 72 | 0 | 20 |

125,759 runs in all. `explore` counts a run as failing only for what a document promises, so `w13` and `w18` are not in this column. [`search/`](data/exp-0117/search/) has what was tried and where faults struck; the commands above write the table of all runs again. A search is no proof.

## How the scenarios were chosen

A rule chooses them, and a test repeats it. For each group it lists what a schedule can show, such as "a report with fail after read-evaluations of a deployment" or "it fails `w17` at `209ae9f` and no check at `f9a021b`". For each such thing, the rarest first, it takes one schedule in a drawn order, unless one that is taken already shows it. [`features.csv`](data/exp-0117/features.csv) has the list, and each description says what its scenario was taken for.

- **Every fault must strike, at each commit that can take it.** That does not mean that it matters. Left out one at a time, 763 of the 1,255 faults change an outcome or a check. In 82 of the 597 scenarios with faults, all of them together change nothing.
- **Equal runs count once.** Runs are compared by what each program does, and not by when a clock moves. In the group about limits the ages that a program finds are a part of it.
- **"Nobody has tried it" is known only against a list** of 9,687 different earlier runs ([list](data/exp-0117/tried-before.txt)). It includes those of both reviews, the 516 above, and the 12,859 that the harness makes when it checks itself. Random runs that were not kept may have been the same.
- 30 scenarios have a fault before a step that `209ae9f` does not have. They run at `f9a021b` only.

## What is predicted

| Commit | Predictions | No check fails | Checks predicted to fail (scenarios) |
|---|---|---|---|
| `209ae9f` | 587 | 344 | `w17` (57), `w8` (53), `w1` (46), `w2` (39), `w14` (32), `w5` (29), `w6` (26), `w7` (21), `w15` (16), `w18` (14), `w12` (13), `w3` (7), `w13` (6), `w16` (5) |
| `f9a021b` | 617 | 571 | `w1` (24), `w18` (16), `w13` (6) |

**What stays at `f9a021b`:**

- **`w1`, the gap:** an evaluation's data changes, or its age runs out, after a deployment has looked at it and before the deployment is recorded. IntelligenceOS's owner has this from W2.
- **`w18`:** a rollback that names no deployment undoes another one than its operator saw. It can name one now.
- **`w13`:** a refused request has no record while the ledger cannot be written. None is possible then.

| Known cause | Checks at `209ae9f` (scenarios) |
|---|---|
| T1, a rollback does not ask for the training run | `w2` (36) |
| T2, old evidence is used when the ledger cannot be read | `w12` (13); with T3 `w5` and `w14` (11 each) |
| T3, a request goes out without a record | `w5` (18), `w14` (21) |
| T4, a report that comes back is passed over | `w7` (21) |
| T5, a deployment looks and records in two steps | `w1` (15), `w3` (7), `w2` (5) |
| T6, it names the wrong deployment before it | `w17` (57), `w8` (53) |
| T7, evidence from the future counts | `w6` (18), `w1` (6) |
| T8, a part of the data is enough | `w15` (16) |
| T9, a promotion compares with other weights | `w16` (5) |
| T10, a binding that nobody can check counts | `w6` (8) |
| The gap in `w1` | `w1` (26) |
| The documents leave it open | `w18` (14), `w13` (6) |

A failure can have two causes. And a check that fails at `209ae9f` and holds at `f9a021b` was not always repaired: the newer program has more steps, so a fault at the same tick can meet another one.

[`predictions.csv`](data/exp-0117/predictions.csv) has every prediction in one table. A prediction also names how each command ends, what each name serves at the end, and the number of records.

## What `w6` and `w9` can show

ADR-0076 asks for the most care here.

- **`w6`** has something to judge in 547 and 564 predictions, and fails in 26 at `209ae9f`. **It has a hole that IntelligenceOS has too.** Only where `max_age` is set does evidence from the future not count. `THREAT_MODEL.md` says so; `ARCHITECTURE.md` and `INTEGRATION_SPEC.md` promise it without that condition. The review measured it: an evaluation 15 minutes ahead passes a gate at `f9a021b`. This is for IntelligenceOS's owner to decide.
- **`w9`** has something to judge in 498 and 519, but only 64 scenarios have a simulation at all. For a deployment or a request it can fail only if an *evaluation* claims to be a simulation: 6 scenarios have one. With a damaged model, `w9` fails for a deployment in four scenarios and for a request in one. The first predictions had none. Where the ledger has no simulation, "`w9` holds" says nothing. The reviewer counted 463 such cases among the 519.
- **`w12` says almost nothing at `f9a021b`.** A request needs a record first there, and a ledger that cannot be read cannot be written. Two scenarios ask it.
- **`w4`, `w10` and `w11` are predicted to fail nowhere.**

## Would a changed program be noticed?

122 damages were put into a copy of the *model*, and the 617 scenarios ran on it ([`damages.csv`](data/exp-0117/damages.csv)).

- **71 are in what the program does. 60 of them show in a new scenario;** the 29 scenarios of W1 notice 37.
- **Eleven show in none.** Among them: a second gateway that takes the place of the first, two requests that read at once, which no scenario here has, and details of a record that no check reads.
- **51 are in the checks. 22 change no result:** these checks could be wrong in that way, and the campaign would not see it. Most concern excuses that no scenario needs.

## The campaign files

Two, in the format `chronos-campaign/2`. They accept nothing and pin for research only.

| File | Scenarios | Runs |
|---|---|---|
| [`intelos-control-209ae9f`](../../rust/campaigns/intelos-control-209ae9f.json) | 587 | 5,870 |
| [`intelos-control-f9a021b`](../../rust/campaigns/intelos-control-f9a021b.json) | 617 | 6,170 |

Ten runs for each scenario, 12,040 in all. Each file names scenarios and predictions by digest, the harness, and the digests of the source and of the program that will run.

**The way from the harness's output to the comparison was rehearsed** with the 29 scenarios of W1, two runs each: 58 of 58 agree at both commits. No new scenario was used.

## What was changed before any run

**After the first look,** at `c328dfb`:

| Before | After |
|---|---|
| Models `+m2` | `+m3`, five corrections |
| Harness `675ed8e` | `857546f`: promotions follow what the scenario says, an unreadable ledger is unreadable also in the middle of a command, and three false readings are gone |
| 614 scenarios, 1,201 predictions | 617 scenarios, 1,204 predictions, chosen anew |
| No evaluation that claims to be a simulation, no second training before a gate | Eight more spaces |
| `w5` and `w14` put down to T2 in 18 scenarios each, `w2` to T1 in 5 | Corrected: T3, and T5 |
| Runs that differ only in where the clock moves counted twice | Once |

**After the second look,** at `015af84`. The model did not change, and neither did the prediction of any scenario that stayed:

| Before | After |
|---|---|
| `moments-commands-9` was not new: the harness's check of itself had made the same run | Replaced. All runs of that check are in the list now |
| Three scenarios about limits showed the programs the same ages as earlier runs | Replaced. Ages are compared now |
| Harness `857546f` | `5d3a7ea`: its check of itself had become too mild |
| Five causes of `w1` (T7) and six of `w13` (T3) | The gap, and "documented" |
| One false sentence about `w9` in the campaign files | Corrected |

No scenario of any version ran. From here on nothing may change.

## Checks

| Check | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 1,157 passed, 0 failed, 10 ignored: helpers that write files, no checks |
| `cargo clippy --release --all-targets -- -D warnings`, `cargo fmt --check` | clean |
| `chronos corpus-check rust/corpus` | 25 of 25 |
| `java tools/Chronos.java verify` | 788 tests passed, all checks pass |
| The reviewer's own model on the final scenarios, run by the author | agrees with all 1,204 predictions |
| The harness at `5d3a7ea`: 76 known scenarios, 3 runs at each commit | 456 runs, none differs |
| The harness's check of itself, 76 scenarios at each commit | 0 missed |
| The 98 damaged copies of the program, at `857546f` | 94 caught, 4 not, as its README says. Nothing that they use changed after that |

## Limits

- **An agreement at `f9a021b` says little about a single scenario.** That no check fails is also what a check would say that sees nothing. So outcomes are compared too, and the same scenarios run at `209ae9f`.
- **The predictions are no blind guess any more.** 998 runs of neighbours agreed. W4 can still find what those did not reach, but it should surprise nobody if all agree.
- **The reviewer has not seen the last corrections.** Its model was run again on the final 617 scenarios, by the author: it agrees with all 1,204 predictions. It is no fully independent witness any more, since both models were corrected with the same real runs.
- **Two failures at `209ae9f` are predicted in a form that no real run has shown.** Their descriptions say so.
- **A promotion can have only one better model,** because the harness makes the answers before the run.
- **Not tested:** two requests to the gateway at once, two gateways, real parallel work, power loss, streaming, tokens, signed policies, speed, and whether an evaluation measures what it should. Each campaign file has the full list.

## Next

W4, the runs, is done: 616 of 617 scenarios came out as predicted at both commits ([EXP-0118](EXP-0118-intelligenceos-control-runs.md)). Nothing above was changed after it.

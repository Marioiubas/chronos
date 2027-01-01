---
title: "EXP-0118 — Does the real IntelligenceOS decide what was predicted? (ADR-0076, W4)"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# EXP-0118 — Does the real IntelligenceOS decide what was predicted? (ADR-0076, W4)

## Question

[EXP-0117](EXP-0117-intelligenceos-control-predictions.md) has 1,204 predictions for 617 fault schedules, at two commits of IntelligenceOS. They were pushed before any of these schedules ran on the real program. Does the real program decide that way?

**Answer: yes in 616 of 617 schedules, and no in one.** That one, `chains-from-the-api-11`, comes out differently at both commits, in all ten runs. **The model is wrong there, and not IntelligenceOS.** The prediction stays as it is and counts as not met.

- **At `f9a021b`, after the repairs of T1 to T10,** nothing fails that was not known: the gap in `w1`, `w13` while the ledger cannot be written, and `w18` for a rollback that does not say what it saw.
- **At `209ae9f`, before the repairs,** T1 to T10 show again, in new schedules. 363 of the 364 predicted failures are there.
- **No check found a new fault of IntelligenceOS.** The review found a small gap in these runs that the checks are told to overlook: a training can leave half of its record ([EXP-0119](EXP-0119-intelligenceos-campaign-triage.md)).

**Corrected after the [AI review](ai-review-intelligenceos-runs.md).** The data and the numbers are right and unchanged. The explanation of the one miss was wrong in part, and several limits were missing.

These are tests of the real program on one Linux host, with a stand-in for the model server and for `codeproof`. They are neither simulated results nor observations of a system in use. They accept nothing and say nothing about speed.

## Setup

| Item | Value |
|---|---|
| Runs | 2027-01-01, 15:45 to 15:50 UTC, a Linux container on x86-64 with 4 cores, one commit after the other ([`times.txt`](data/exp-0118/runs/times.txt)) |
| Harness | IntelligenceOS `5d3a7ea`, as in the campaign files, clean tree |
| Programs | Built from the two commits, with the digests of the campaign files |
| Predictions | Chronos `57ead85`, pushed before the first run and unchanged since |

```sh
# in IntelligenceOS, harness/fault-schedule/; NAMES are the scenarios of the campaign file
./build.sh f9a021b BUILD
python3 harness.py run --build BUILD --out RUNS --runs 10 NAMES
# in Chronos, in rust/
cargo test --release --test intelos_campaign     # compares all 12,040 runs again, and every step of the first ones
```

The campaign ran once, here and not in CI. No run was repeated or left out.

## Results

| Commit | Scenarios | Runs | Agree | A predicted failure seen | Discrepancies | Not observable | Not exercised |
|---|---|---|---|---|---|---|---|
| `209ae9f` | 587 | 5,870 | 96,860 | 3,630 | 40 | 0 | 57,960 |
| `f9a021b` | 617 | 6,170 | 103,700 | 450 | 40 | 0 | 62,400 |

These count single results: outcomes, checks and measurements. The 40 are four results of the same scenario, ten times each. No run was inconclusive.

**How often each check was judged,** in scenarios ([`counts.csv`](data/exp-0118/counts.csv)). All ten runs of a scenario gave the same.

| | `w1` | `w2` | `w3` | `w4` | `w5` | `w6` | `w7` | `w8` | `w9` |
|---|---|---|---|---|---|---|---|---|---|
| `209ae9f`: holds | 411 | 57 | 450 | 94 | 65 | 521 | 9 | 404 | 498 |
| `209ae9f`: fails | 46 | 39 | 7 | 0 | 29 | 26 | 21 | 53 | 0 |
| `209ae9f`: nothing to judge | 130 | 491 | 130 | 493 | 493 | 40 | 557 | 130 | 89 |
| `f9a021b`: holds | 454 | 99 | 478 | 87 | 87 | 564 | 30 | 478 | 519 |
| `f9a021b`: fails | 24 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `f9a021b`: nothing to judge | 139 | 518 | 139 | 530 | 530 | 53 | 587 | 139 | 98 |

| | `w10` | `w11` | `w12` | `w13` | `w14` | `w15` | `w16` | `w17` | `w18` |
|---|---|---|---|---|---|---|---|---|---|
| `209ae9f`: holds | 587 | 587 | 7 | 25 | 62 | 444 | 92 | 73 | 21 |
| `209ae9f`: fails | 0 | 0 | 13 | 6 | 32 | 16 | 5 | 57 | 13 |
| `209ae9f`: nothing to judge | 0 | 0 | 567 | 556 | 493 | 127 | 490 | 457 | 553 |
| `f9a021b`: holds | 617 | 617 | 2 | 34 | 87 | 481 | 87 | 82 | 18 |
| `f9a021b`: fails | 0 | 0 | 0 | 6 | 0 | 0 | 0 | 0 | 15 |
| `f9a021b`: nothing to judge | 0 | 0 | 615 | 577 | 530 | 136 | 530 | 535 | 584 |

- **`w6` is narrower than it sounds.** At `f9a021b`, 26 deployments rest on an evaluation that no longer counted when they were recorded, and `w6` holds in all of them, because it looks at the time of the decision. `w1` reports 24 of them. The other two are reported by no check: the weights in the configuration changed in between (`rules-promote-over-other-weights-4` and `-6`). In 194 of the 564 scenarios there was no bad evidence at all.
- **`w11` does not look at NeuralSurgeon's records,** neither in the model nor in the harness. A failed training can leave one.
- **More than half of the results on checks are "nothing to judge":** 54.9 % at `209ae9f` and 56.2 % at `f9a021b`.
- **The group with no placed fault** has 20 scenarios. At `f9a021b` nothing fails in them. That is not so for every schedule without a fault: 9 of the 15 failures of `w18` need none. At `209ae9f` seven fail, each as predicted: T1, T4, T6 and T8 need no fault.
- **`w12` is judged in two scenarios at `f9a021b`,** and 461 of the 519 passes of `w9` are in scenarios without a simulation, where it can hardly fail. EXP-0117 says more about both.

## The prediction that did not come out

`chains-from-the-api-11` sends five changes to the control API. The answer to the first rollback (command 6) is held back for 70 ticks. Meanwhile the next deployment (command 7) arrives.

| | The model | The real program |
|---|---|---|
| Command 7 | waits until command 6 has its answer | starts at once: the work of command 6 is over |
| Command 8 is killed before its answer, and the control API with it | command 9 is waiting there and dies too | command 6 is still without its answer and dies too; command 9 comes later, to a new control API, and is recorded |
| At the end | `x` serves `b`, 8 records | `x` serves `a`, 9 records |
| `w18` | fails | holds |

**In the source,** the control API holds `write_lock` only while it decides and records (`src/api.rs`, `deploy` and `rollback`). The lock is free before the answer is sent. So the model's rule "the next one waits for the answer" is wrong.

**Why nobody saw it earlier.** The harness holds an answer back by stopping the thread that would send it. A request that is *already waiting* for the lock has just been woken on that same thread, and cannot run until the answer is out. So it looks as if it waited for the answer. A request that comes *later* runs on another thread and goes in at once. Nearly every earlier run had met only the first case, and the model took it for a rule of the program. The reviewer's own model has the same mistake: it agreed with this prediction.

This page first blamed a rule in the harness that holds such a request. **That was wrong:** without the rule, the scenarios that use the API (34 and 38) come out the same.

**Is it harmful?** Nothing here says so. Changes still happen one after the other, and both commits behave alike. It is ordinary for a server to take the next request while an answer is on its way.

**The kind (ADR-0052 §7) is 1, a model error.** The reviewer came to it without knowing this reading. A corrected model is in [EXP-0119](EXP-0119-intelligenceos-campaign-triage.md).

## Is it too good?

A comparison that never objects may be blind. This one objected once. Three more things were tried.

**1. Every step is compared, and not only the end.** The campaign compares how commands end. Here each read of the ledger, each record, answer, fault and kill was compared with the model, with its tick.

- In all 1,204 pairs of scenario and commit, the ten runs are alike in every step.
- In 1,199 of them the first run is the model's, step by step.
- **The other five are three scenarios with the same mistake of the model:** `chains-from-the-api-11` at both commits, `api-two-at-once-2` at both, and `chains-from-the-api-5` at `209ae9f`. In the last two only the ticks differ, so the campaign counts them as agreeing. They do not show that the model is right.

The test `the_real_program_takes_the_steps_of_the_model` repeats this, and names the five ([steps](data/exp-0118/steps-f9a021b.txt)).

**2. Wrong predictions are noticed.** The runs of `f9a021b` were compared with the predictions for `209ae9f`: 13,040 discrepancies and 1,510 gaps, with discrepancies in 351 of 587 scenarios ([text](data/exp-0118/control-the-other-commits-predictions.txt)).

**3. A damaged program is noticed, but not everywhere.** The 617 scenarios ran once on each of 98 damaged copies of `f9a021b`, those of [EXP-0115](EXP-0115-intelligenceos-control-harness.md) ([`damages.csv`](data/exp-0118/damages.csv)).

| | Copies |
|---|---|
| A check fails that does not fail otherwise | 54 |
| No check fails, but a command ends differently or the number of records differs | 19 |
| **Nothing differs** | **25** |

**So the campaign says nothing about at least 25 safeguards,** of the 98 that were tried. No scenario of it asks for them:

- **What makes evidence count (10):** a binding of a strange shape (3), a bound file that is gone, too few items, a report of an unknown schema, a report that nobody checked, two kinds of claim to be a simulation, and an evaluation that does not say its weights. **That `w6` and `w9` hold does not cover these.**
- **When a waiver may excuse a training run (7).**
- **A policy that was edited after its approval (4):** providers, tasks, classes of data, settings of the gateway.
- **A promotion of a model that is no better, and an envelope that is read twice.**
- **Two details of a report's name** that the other safeguards make harmless, as the harness's README says.

The known scenarios of the harness do notice the first 23, one scenario for most of them. They are no part of the campaign: they were written for these copies.

**The reviewer damaged 13 other things, and 4 of them change nothing either:** every record of a request names the model "nobody", every record of a deployment says that the policy was not approved, the health page always says "ok", and an error of the model server leaves no record of the outcome. So no check compares what a record *says* with what was done. The other nine were noticed.

**The model fails where the program fails.** 30 of these damages were also put into the *model* before the runs (EXP-0117). In 21 of them, as many scenarios notice the damaged program as notice the damaged model; for evidence that is never too old both are 84. In the other nine the numbers differ. The pairs were matched by hand, and no one has looked at why.

## What this does not say

- **Not 12,040 pieces of evidence.** Ten equal runs are one result. There are 1,204 of those, and a scenario at two commits is hardly two independent ones.
- **Not that the model is right about the control API.** Three scenarios show that it is not. What it says about a request that arrives while an answer is on its way is wrong, and no other scenario of the campaign asks.
- **Not that IntelligenceOS has no fault.** The model was built from the source of these two commits. A mistake that a reader of the source would also make can hide in both. That happened here, twice independently.
- **Not that every placed fault matters.** 763 of 1,255 change an outcome or a check (EXP-0117).
- **Not that every safeguard was asked.** 25 of 98 damages go unnoticed, and 4 of the reviewer's 13.
- **Not that model and checks are two opinions.** The same 18 rules, with the same exceptions, are in the model and in the harness.
- **Not that an answer on its way holds up the next request in use.** Here the harness makes it so.
- **Not which program ran.** The harness does not record the digest of the program. It was compared by hand before the runs, and the test copies it from the campaign file.
- **Not tested:** what a record says beyond its result, the health page, errors of the model server, two requests to the gateway at once, two gateways, real parallel work, power loss, streaming, tokens, signed policies, speed, and whether an evaluation measures what it should.
- **No person has reviewed these runs.** An AI agent did.

## Data

In `data/exp-0118/`:

- `observations/`: what the harness saw, all 12,040 runs, one file for ten runs.
- `results/`: the two comparisons. The tables with one line for each single result (52 MB) are not kept; the test makes them again.
- `steps-*.txt`: every step of the first run of each scenario, one scenario in each line: tick, command, step. `#` is a record, `=` an answer with its code, `!` a fault, `x` a kill.
- `records-*.tar.xz`: the full log and the output of every command, for all runs.
- `runs/`: what the harness printed, and the times.
- `damages.csv`: the damaged copies, and whether W2's known scenarios notice them.

## Checks

| Check | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 1,159 passed, 0 failed, 10 ignored: helpers that write files, no checks |
| `cargo clippy --release --all-targets -- -D warnings`, `cargo fmt --check` | clean |
| `chronos corpus-check rust/corpus` | 25 of 25 |
| `java tools/Chronos.java verify` | all checks pass |
| Scenarios, predictions, campaign files and model since `57ead85` | unchanged, by `git diff` |
| Keys, tokens or addresses in the raw data | searched for by pattern, none found |

## Next

Done since, in [EXP-0119](EXP-0119-intelligenceos-campaign-triage.md): the review, the triage, a fourth revision of the model, small counterexamples, and the report to IntelligenceOS's maintainer.

## AI assistance

Claude ran the campaign, compared the results, damaged the copies and wrote this record. The student should be able to explain why one wrong prediction is worth more than a thousand right ones, why the harness could hide it, and why ten equal runs are not ten pieces of evidence.

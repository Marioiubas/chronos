---
title: "EXP-0103 — What should the real NeuralSurgeon do in scenarios nobody has tried? (ADR-0073, N3)"
type: experiment
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# EXP-0103 — What should the real NeuralSurgeon do in scenarios nobody has tried? (ADR-0073, N3)

## Question

N2 showed that the harness repeats what was known. A test of the *model* needs scenarios that nobody has run, and predictions that nobody can change afterwards. Which scenarios are these, and what does the model say of each?

**Answer:** 163 scenarios with 222 predictions, committed before any of them ran on the real program.

- **At the newest commit, `afa2700`, no check is predicted to fail** in any of the 163. If one does, the model is wrong or NeuralSurgeon has a fault that nobody knows. In 104 of them a fault is aimed at a step of the repaired program, one for each step and kind of fault.
- **At the first commit, `6f4e202`, 32 of 59 are predicted to fail a check.** Each such check failed before in a trial that shares a condition with the scenario. In two scenarios the failure shows in a file where no trial had seen it: a damaged `findings.json` when two analyses write at once (`n1`, the cause of T4).

**The first version, `2b296eb`, had errors, and an AI review found them** ([review and answers](ai-review-neuralsurgeon-predictions.md)). Ten predictions at `6f4e202` did not follow from the source. None of the scenarios had run, so they were replaced. See [What was changed](#what-was-changed-after-the-review).

**These are simulated results.** They say nothing about the real program until N4 runs them.

## Setup

| Item | Value |
|---|---|
| Models | `neuralsurgeon-run-6f4e202` and `neuralsurgeon-run-afa2700` ([EXP-0096](EXP-0096-neuralsurgeon-run-record-model.md), [EXP-0102](EXP-0102-neuralsurgeon-kept-model.md)) |
| Search and predictions | Chronos `5c847865da22035d73ca9b3a6907a0b02b8bde76`, clean tree, Rust 1.97.0. The models have not changed since |
| Harness for N4 | NeuralSurgeon `ba7369e2171161b165c14fc17083ce2eeb5cba788bda43e8b32c378372beb6a5` in the draft [pull request 16](https://github.com/Marioiubas/NeuralSurgeon/pull/16) |
| Machine | Linux x86_64 container, 4 cores |

```sh
chronos explore docs/06-experiments/data/exp-0103/spaces/neuralsurgeon-readers.json OUT
cargo test --release --test neuralsurgeon_campaign        # in rust/
chronos predict rust/differential/neuralsurgeon-run/NAME.json OUT runs=10 model=neuralsurgeon-run-afa2700
```

## The search

Six spaces: one with commands only, and five with commands and up to three faults, which strike at a named step. A fault is a kill, a pause, or a full disk.

| Space | Schedules of faults that are possible | Tried | Runs |
|---|---|---|---|
| Two writers | 93,529 | 1,000 | 10,000 |
| Full disk | 6,513 | 1,250 | 10,000 |
| Resumed again | 52,651 | 550 | 9,900 |
| Adapters | 6,314 | 2,000 | 9,940 |
| Readers | 436,113 | 2,000 | 9,755 |
| No faults | none | none | 12 |

Each schedule is tried with several groups of commands. 305 runs were left out because two pauses of one thread overlap. [`search/`](data/exp-0103/search/) has what was tried, what was left out, and at which steps a fault struck and in which state. The table of all 49,607 runs is not in the repository; the commands above write it again.

[`classes.csv`](data/exp-0103/classes.csv) sorts the runs in which every fault strikes by the checks that fail at the two commits. There are 37 classes in 48,711 runs; two classes and 12 runs are without faults. **At `afa2700` no check fails in any of them.** A search is no proof.

## How the first 59 were chosen

A rule chose them, and a test repeats it. In a drawn order it takes one run of each class, the rarest class first, and then more. A run fits only if:

- every fault strikes at both commits, and at least one check has something to judge;
- it does not come to a place where the model of `6f4e202` is known to be wrong: a training that starts while the disk is full, a late error, or two programs that write different things into one open file.

It is preferred if its result stays the same when each command and each pause comes one or two ticks earlier or later, alone, and when steps take a tick more, in 20 drawn ways.

| Group | Scenarios | What is new in it |
|---|---|---|
| Two writers | 15 | A kill at any step while two processes write |
| Full disk | 10 | A full disk at any write, together with a kill |
| Resumed again | 10 | A resumed run that is cut short and resumed again |
| Adapters | 9 | Registrations at once, held up, killed, or without room |
| Readers | 9 | An analysis while the run trains, ends or was killed |
| **No placed fault** | 6 | |

**3 of the 59 depend on the exact order of the steps.** The harness counts the same ticks as the model, and each such scenario says so.

### What the 59 do not cover

- **Ten of the 37 classes,** with 2,192 of the 48,711 runs. In nine of them two programs at `6f4e202` write into the same files at once and damage them. That is T4. The model of that commit cannot say what such a file holds, so there is no prediction to compare. The tenth was seen once, and its result depends on the exact order.
- **Not every step.** The two-writers space has kills at 31 steps, and its 15 scenarios have two faults each.
- **A full disk** is met by a stats file, a `meta.json`, a state file or the findings here, never by a snapshot. The 104 have that one.
- **`n3`** is asked in four of them, because few resumes find a snapshot that is newer and incomplete. **`n7` and `n8`**, the registry, are asked in ten.

## The 104 aimed at the repaired program

Many steps of `afa2700` are the repairs of T1 to T19: a lock, a heartbeat, findings that are taken back. `6f4e202` does not have them, so a scenario for both commits cannot strike there. For `afa2700` alone a second rule takes, for each step:

| Fault | Scenarios |
|---|---|
| A kill before it, for every step | 72 |
| A full disk at it, if it writes | 13 |
| A pause of 20 ticks before it, if `6f4e202` has no such step | 19 |

For seven steps the number says at which place in the source it stands (`remove-findings`, `read-status`, `analyze`, `read-cache`, `read-record`, `lock`, `unlock`), and each place has its own scenario. A few others, such as `append-event`, stand at several places too and have one scenario for each kind of fault. Where one is only reached after another fault, that fault comes first (8 scenarios). The rule prefers a run in which two programs are at work, then one whose result does not depend on the exact order; 7 do depend on it. During each of the 19 pauses another program works in the same run or under the same name, or wants the lock.

## What is predicted

| Commit | Predictions | No check fails | Checks predicted to fail (scenarios) |
|---|---|---|---|
| `6f4e202` | 59 | 27 | `n2` (16), `n4` (15), `n5` (6), `n1` (2), `n6` (2), `n7` (1), `n8` (1) |
| `afa2700` | 163 | 163 | none |

Each scenario's description says that it was not tried, which checks should fail at each commit, and in which trials the same check failed under one of the same conditions. [`predictions.csv`](data/exp-0103/predictions.csv) has all of it in one table. A prediction also names the outcome: how each command ends, and what each run directory and the registry hold.

How many predictions ask each check:

| | `n1` | `n2` | `n3` | `n4` | `n5` | `n6` | `n7` | `n8` |
|---|---|---|---|---|---|---|---|---|
| `6f4e202`, of 59 | 59 | 38 | 4 | 47 | 36 | 50 | 10 | 10 |
| `afa2700`, of 163 | 162 | 73 | 8 | 112 | 106 | 130 | 35 | 35 |

## The campaign files

[`neuralsurgeon-run-6f4e202`](../../rust/campaigns/neuralsurgeon-run-6f4e202.json) and [`neuralsurgeon-run-afa2700`](../../rust/campaigns/neuralsurgeon-run-afa2700.json), in the format `chronos-campaign/2` ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md)). They accept nothing and pin for research only. Each names the scenarios and predictions by digest, the harness, the digest of the source files that run, and ten runs for each scenario: 590 and 1,630, 2,220 in all.

**A silent check is a gap.** If the model always has something for a check to judge, and in a run the check has nothing, the run is not counted as agreement. The same holds for a missing outcome, or if no fault was made ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2026-12-29-a-silent-check)).

Two of NeuralSurgeon's four commits are here. The two in between have known scenarios only.

## What was changed after the review

| At `2b296eb` | Now |
|---|---|
| 59 scenarios, 118 predictions, 1,180 runs | 163 scenarios, 222 predictions, 2,220 runs |
| 37 scenarios fail a check at `6f4e202` | 32 |
| Ten predictions at `6f4e202` were wrong, and 110 runs could never have counted | A rule leaves such places out; the harness counts a kill after a write without room |
| No fault at the repaired steps | 104 scenarios |
| A silent check agreed | It is a gap |

40 of the first 59 scenarios are the same, and 19 were replaced. **No scenario of either version has run on the real program.** The review itself, with its nine findings, is [here](ai-review-neuralsurgeon-predictions.md).

The same reviewer looked again at `f50420f` and found no wrong prediction and no scenario that cannot count. But in 12 of the 19 pauses no other program had to do with the paused one. The rule asks for that now, and 14 of the 19 scenarios were replaced. In a third look the reviewer worked out those 14 from the source and found no wrong prediction.

**They have run since: [EXP-0104](EXP-0104-neuralsurgeon-campaign-runs.md).** Nothing on this page or in the predictions was changed after that. One scenario, `resumed-again-ends-interrupt`, turned out to be impossible.

## Limits

- **The harness runs each scenario in one order.** Ten equal runs show that the harness repeats itself, not that another order gives the same.
- **An agreement at `afa2700` says little about each single scenario.** That no check fails is also what a check would say that sees nothing. So the outcomes are compared too, and the same scenarios run at `6f4e202`, where 32 should fail.
- **The model of `6f4e202` is wrong in the three places named above.** A rule keeps the scenarios away from them. It was written after they were known, so others could still be there. A fourth is known and does not matter here: on a full disk the real program stops at `tensors.json`, before `meta.json` ([EXP-0100](EXP-0100-neuralsurgeon-harness.md)). One run gets two ticks ahead of the model by it, and no prediction depends on that.
- **An agreement in the 104 says that a repair withstands one fault at one place,** in one order of steps. Eight of them have a second fault, but only to reach the place. Two faults that work together are in the first 59.
- **A run that looks dead and then goes on is in only four of the 104:** a pause and a kill before `remove-findings 3`, and a kill before `analyze` 2 and 3. A silent run is taken for dead after more than 15 ticks. In the other pauses of a training the analysis asks before that, finds the run alive and saves nothing. Two of them, `heartbeat` and `rename-tensors`, are asked at exactly 15, which still counts as alive.
- **In the pause before `claim-dir` the other run has its name already.** So nobody takes the name away during the pause, and the paused run gets `r-2` as it would without it.
- **`agrees` counts what was seen.** A harness may say `not_observable`, and that is no gap. NeuralSurgeon's harness says it only for runs that do not count. N4's record is to say how often each check was judged.
- Not here: power loss, a write cut in half, several workers, a GPU, macOS, and T20: it needs a run that stands still and has a heartbeat again, or stands still only after its last one.
- **The author of the model wrote the rule too.** An AI agent reviewed it, and no person has.

## AI assistance

Claude wrote the spaces, the rule, the predictions and this record. The student should be able to explain why predictions are committed first, why the first commit is tested although it is repaired, and what a run would mean in which a check fails at `afa2700`.

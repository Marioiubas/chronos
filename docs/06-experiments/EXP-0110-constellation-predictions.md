---
title: "EXP-0110 — What should Constellation's executor do in fault schedules nobody has tried? (ADR-0075, K3)"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# EXP-0110 — What should Constellation's executor do in fault schedules nobody has tried? (ADR-0075, K3)

## Question

[K2](EXP-0109-constellation-harness.md) showed that the harness repeats what was known. A test of the *model* needs schedules that nobody has run, and predictions that nobody can change afterwards. Which schedules are these, and what does the model say of each?

**Answer:** 246 scenarios with 474 predictions, committed before any of them ran on the real program.

- **At the repaired commit, `f38e3d1`, 239 of 246 should fail no check.** The other seven fail `k4`, all by T7, the gap that is known and not dangerous. If anything else fails, the model is wrong or Constellation has a fault that nobody knows.
- **At the older commit, `0a79ab6`, 197 of 228 should fail a check.** Each has a known cause, T1 to T7 or one of two companions, and each cause was seen on the real program before.
- **So no new fault is predicted.** What is new is the schedules: longer chains of runs with restores between them, two devices failing in one recovery, faults while a run ends with an error, and kills at every step of a task's files.

**An AI review looked three times and found no wrong prediction.** It did find wrong names, claims that went too far, and paths of the repaired code that nothing reached. All were corrected before any run ([review and answers](ai-review-constellation-predictions.md)).

**These are simulated results.** They say nothing about the real program until K4 runs them.

## Setup

| Item | Value |
|---|---|
| Models | `constellation-exec-0a79ab6` and `constellation-exec-f38e3d1` ([EXP-0108](EXP-0108-constellation-executor-model.md)), unchanged |
| Search and predictions | Chronos `35ac48e6898b390cb7e0b60f0f3c8c5c36eca777`, clean tree, Rust 1.97.0 |
| Harness for K4 | Constellation `728e62857d4ee1e107282f79db137c60f7bdba52`, the draft [pull request 3](https://github.com/Marioiubas/constellation-phase0/pull/3) |
| Machine | Linux x86_64 container, 4 cores |

```sh
chronos explore docs/06-experiments/data/exp-0110/spaces/constellation-chains.json OUT
cargo test --release --test constellation_campaign        # in rust/
chronos predict rust/differential/constellation-exec/NAME.json OUT runs=10 model=constellation-exec-f38e3d1
```

## The search

Nine spaces of schedules. A fault is an error or a time-out that a device answers at a named call, a calculation that hangs, a kill at a named step, or a full disk. The search runs at `f38e3d1`.

| Space | Schedules of faults that are possible | Tried | Runs | Runs that fail a check | Scenarios taken |
|---|---|---|---|---|---|
| Chains of runs and restores | 339,443 | 480 | 8,034 | 102 | 39 |
| Two devices in one recovery | 6,490 | all | 6,490 | 2 | 49 |
| A run that ends with an error | 1,961,730 | 500 | 6,882 | 0 | 44 |
| A task's files at every step | 168,256 | 400 | 4,700 | 0 | 44 |
| The unmodified program | 75,664 | 600 | 5,229 | 0 | 19 |
| Paths of the repairs | 8,951 | 550 | 9,900 | 0 | 18 |
| A `free` that fails later | 3,602 | all | 7,204 | 0 | 19 |
| A fault when all is done | 17 | all | 34 | 0 | 6 |
| **No placed fault** | none | none | 42 | 0 | 8 |

48,515 runs in all, and 104 fail a check: `k4`, by T7. Each schedule is tried with several groups of commands; 12,355 runs were left out because their faults do not fit together. [`search/`](data/exp-0110/search/) has what was tried and where faults struck. The table of all runs is not in the repository; the commands above write it again. A search is no proof.

## How the scenarios were chosen

A rule chooses them, and a test repeats it. For each space it lists what a schedule can show, such as "restore answers a time-out while work is out" or "it fails `k4` and `k9` at `0a79ab6` and no check at `f38e3d1`". It takes one schedule for each such thing, the rarest first, and then more in a drawn order. Every fault must strike. [`features.csv`](data/exp-0110/features.csv) has the list, and each description says what its scenario was taken for.

**"Nobody has tried it" is known only against a list.** 2,677 earlier schedules were kept or can be drawn again, 2,064 of them different ([list](data/exp-0110/tried-before.txt)). None of the 246 is among them. Hundreds of thousands of random schedules of [EXP-0106](EXP-0106-constellation-repair-linux.md) to EXP-0108 were not kept, so nobody can show that none of those was the same.

18 scenarios have a kill before a step that `0a79ab6` does not have. They run at `f38e3d1` only.

## What is predicted

| Commit | Predictions | No check fails | Checks predicted to fail (scenarios) |
|---|---|---|---|
| `0a79ab6` | 228 | 31 | `k4` (141), `k9` (89), `k6` (73), `k5` (65), `k8` (31), `k7` (22), `k2` (11) |
| `f38e3d1` | 246 | 239 | `k4` (7) |

| Known cause | Scenarios at `0a79ab6` | at `f38e3d1` |
|---|---|---|
| T1, memory of a device that failed is freed in the same run | 113 | |
| T3, a failed `free` is passed over | 107 | |
| T5, an old result stays after a failed task | 18 | |
| T4, an infinite result | 17 | |
| T6, a fault while old work is cleared up is told to nobody | 13 | |
| `wait` itself has too little memory | 11 | |
| T2, two calculations without memory | 5 | |
| A full disk at the report | 5 | |
| T7, memory of a restored device with old work is freed in the run | 4 | 7 |

A scenario can have several causes. How many predictions ask each check:

| | `k1` | `k2` | `k3` | `k4` | `k5` | `k6` | `k7` | `k8` | `k9` | `k10` |
|---|---|---|---|---|---|---|---|---|---|---|
| `0a79ab6`, of 228 | 211 | 228 | 160 | 172 | 228 | 228 | 166 | 49 | 159 | 48 |
| `f38e3d1`, of 246 | 227 | 246 | 161 | 189 | 246 | 246 | 165 | 67 | 160 | 66 |

[`predictions.csv`](data/exp-0110/predictions.csv) has every prediction in one table. A prediction also names the outcome: how each command ends, which devices are told and put in quarantine, and how much memory stays.

**The six `too-late` scenarios fail no check, and still show something odd.** A device fails at an operation that no output needs, when every output is already there. If no recovery is left, the run fails all the same, because the limit is asked before the question whether anything is left to do. Only the outcome shows it. It may be intended; Constellation's maintainer knows.

## Would a changed executor be noticed?

33 damages were put into a copy of the *model*, and the 246 scenarios ran on it ([`damages.csv`](data/exp-0110/damages.csv)).

- **Both wishes from K2 are met.** One recovery too few shows in 35 new scenarios, and memory freed before the queue is empty in 111.
- **Two damages are noticed by nothing** at either commit: `release` without emptying the queues, and copies on a failed device that stay valid. Other rules seem to cover both, which is not proved.
- **Three show in one or two scenarios only** at `f38e3d1`: `restore` answering for any device, a report that forgets what was done again, and a device that fails before the run being counted as a recovery.
- **The table counts what the model notices.** The harness cannot see how a run ended in a task that was killed, so in three lines it would notice up to ten scenarios fewer.

## The campaign files

Four, in the format `chronos-campaign/2`. They accept nothing and pin for research only.

| File | Scenarios | Ways to run | Runs |
|---|---|---|---|
| [`constellation-exec-0a79ab6`](../../rust/campaigns/constellation-exec-0a79ab6.json) | 228 | scripted device, real CPU device | 4,560 |
| [`constellation-exec-0a79ab6-program`](../../rust/campaigns/constellation-exec-0a79ab6-program.json) | 17 | the unmodified program | 170 |
| [`constellation-exec-f38e3d1`](../../rust/campaigns/constellation-exec-f38e3d1.json) | 246 | scripted device, real CPU device | 4,920 |
| [`constellation-exec-f38e3d1-program`](../../rust/campaigns/constellation-exec-f38e3d1-program.json) | 24 | the unmodified program | 240 |

Ten runs for each scenario and way, 9,890 in all. Each file names scenarios and predictions by digest, the harness, and the digests of the source and of the programs that will run.

**The way from the harness's output to the comparison was rehearsed** with the 19 scenarios that were known already, two runs each: no gap and no discrepancy at both commits. No new scenario was used.

## What was changed before any run

| At `184793f` | Now |
|---|---|
| 203 scenarios, 388 predictions, 8,170 runs | 246 scenarios, 474 predictions, 9,890 runs |
| 44 descriptions named the wrong known fault | Corrected |
| "Not tried" | "Not among the 2,677 earlier schedules that were kept" |
| Four paths of the repaired code reached by nothing | 43 more scenarios |

**The 388 first predictions are the same** but for the digest of their scenario, whose description changed. From here on nothing may change.

## Checks

| Check | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 1,090 passed, 0 failed, 6 ignored: helpers that write files or tables, no checks |
| `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | clean |
| `chronos corpus-check rust/corpus` | 16 of 16 |
| `java tools/Chronos.java verify` | 788 tests passed, all checks pass |
| The reviewer's own simulation, 18,960 runs | agrees with all 474 predictions |

## Limits

- **An agreement at `f38e3d1` says little about a single scenario.** That no check fails is also what a check would say that sees nothing. So outcomes are compared too, and the same scenarios run at `0a79ab6`, where most should fail.
- **In four scenarios one fault changes nothing:** `chains-run-restore-run-1`, `chains-restore-first-1`, `late-free-run-run-13`, and at `0a79ab6` `chains-run-restore-run-run-4`. They are schedules with one fault less.
- **Four predicted failures cannot be seen,** because the task is killed: `k5` and `k9` of `files-three-6`, and `k9` of `files-three-7` and `files-three-18`, all at `0a79ab6`. Nobody may count them as reproduced. The comparison passes over "not observable" in silence, so K4 must count those.
- **With the real CPU device a run can be inconclusive by bad luck.** The executor waits only 10 ms for old work when a run begins. This concerns 12 scenarios at `0a79ab6` and 13 at `f38e3d1`.
- **Not compared with the real program before:** an operation that no output needs, for 15 scenarios. The model and the reviewer have only the source for it.
- **The campaign format asks whether a fault was injected.** The harness always lists every fault of the file there, so that question never fails. The number of faults that struck is compared, and does the work.
- **Not tested:** an error that is no device's fault, an unknown device, the numbers in a report that no check reads, real GPUs, speed, and how Constellation chooses devices.
- Nine descriptions give only the name of a group as the reason they were taken. They stay so.

## Next

K4, on the owner's word: the runs. They have run since, and all agree: [EXP-0111](EXP-0111-constellation-campaign-runs.md).

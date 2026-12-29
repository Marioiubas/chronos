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

**Answer:** 59 scenarios with 118 predictions at two commits, committed before any of them ran on the real program.

- **At the newest commit, `afa2700`, no check is predicted to fail.** If one does, the model is wrong or NeuralSurgeon has a fault that nobody knows.
- **At the first commit, `6f4e202`, 37 of the 59 are predicted to fail a check.** Most have the cause of a known trial. One kind is new, seen in the model only: a damaged `findings.json` when an analysis writes at the same time as the run's own (`n1`, in two scenarios).

**These are simulated results.** They say nothing about the real program until N4 runs them.

## Setup

| Item | Value |
|---|---|
| Models | `neuralsurgeon-run-6f4e202` and `neuralsurgeon-run-afa2700` ([EXP-0096](EXP-0096-neuralsurgeon-run-record-model.md), [EXP-0102](EXP-0102-neuralsurgeon-kept-model.md)) |
| Search and predictions | Chronos `5c847865da22035d73ca9b3a6907a0b02b8bde76`, clean tree, Rust 1.97.0 |
| Harness for N4 | NeuralSurgeon `7c7d0b5316db997f1d935fafec220c73da51ada64c26a5da88a94d08145a5d43` in the draft [pull request 16](https://github.com/Marioiubas/NeuralSurgeon/pull/16) |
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

[`classes.csv`](data/exp-0103/classes.csv) sorts the runs with a fault by the checks that fail at the two commits. There are 37 classes in 48,711 runs. **At `afa2700` no check fails in any of them.** A search is no proof.

## How the 59 were chosen

A rule chose them, and a test repeats it. In a drawn order it takes one run of each class, the rarest class first, and then more. A run fits only if every fault strikes at both commits. It is preferred if its result stays the same in each of these cases:

- each command and each pause comes one or two ticks earlier or later, alone;
- steps take a tick more, in 20 drawn ways.

| Group | Scenarios | What is new in it |
|---|---|---|
| Two writers | 15 | A kill at any step while two processes write |
| Full disk | 10 | A full disk at any write, together with a kill |
| Resumed again | 10 | A resumed run that is cut short and resumed again |
| Adapters | 9 | Registrations at once, held up, killed, or without room |
| Readers | 9 | An analysis while the run trains, ends or was killed |
| **No placed fault** | 6 | |

**12 of the 59 depend on the exact order of the steps,** 11 of them with two writers. There the first commit has a race, and every result depends on who comes first. The harness counts the same ticks as the model, and each such scenario says so. One class of the 37 has no run that fits: an analysis that damages the findings and that the end of the run also overtakes, seen once.

## What is predicted

| Commit | Predictions | No check fails | Checks predicted to fail (scenarios) |
|---|---|---|---|
| `6f4e202` | 59 | 22 | `n4` (18), `n2` (16), `n5` (11), `n6` (11), `n1` (5), `n7` (1), `n8` (1) |
| `afa2700` | 59 | 59 | none |

Each scenario's description says that it was not tried, which checks should fail at each commit, and in which trial such a failure was seen before. [`predictions.csv`](data/exp-0103/predictions.csv) has all of it in one table. A prediction also names the outcome: how each command ends, and what each run directory and the registry hold.

`n3` is asked in only four scenarios, because few resumes find a snapshot that is newer and incomplete.

## The campaign files

[`neuralsurgeon-run-6f4e202`](../../rust/campaigns/neuralsurgeon-run-6f4e202.json) and [`neuralsurgeon-run-afa2700`](../../rust/campaigns/neuralsurgeon-run-afa2700.json), in the format `chronos-campaign/2` ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md)). They accept nothing and pin for research only. Each names the scenarios and predictions by digest, the harness, the digest of the source files that run, and ten runs for each scenario: 1,180 in all.

Two of NeuralSurgeon's four commits are here. The two in between have known scenarios only.

## The review

An AI agent that wrote none of this is to review it. Until then this record is not finished. A prediction that it finds wrong can still be corrected, openly, because none has run.

## Limits

- **The harness runs each scenario in one order.** Ten equal runs show that the harness repeats itself, not that another order gives the same.
- **An agreement at `afa2700` says little about each single scenario.** That no check fails is also what a check would say that sees nothing. So the outcomes are compared too, and the same scenarios run at `6f4e202`, where 37 should fail.
- **On a full disk the model of `6f4e202` takes a step or two that the real program does not take** ([EXP-0100](EXP-0100-neuralsurgeon-harness.md)). Only scenarios whose results do not depend on it were chosen.
- Not here: power loss, a write cut in half, several workers, a GPU, macOS, and T20: it needs a run that stands still and has a heartbeat again, or stands still only after its last one.
- **The author of the model wrote the rule too.** The review was made by an AI agent, and no person has reviewed this.

## AI assistance

Claude wrote the spaces, the rule, the predictions and this record. The student should be able to explain why predictions are committed first, why the first commit is tested although it is repaired, and what a run would mean in which a check fails at `afa2700`.

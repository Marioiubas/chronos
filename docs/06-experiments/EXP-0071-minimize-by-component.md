---
title: "EXP-0071 — Does minimizing by component give smaller failures? (ADR-0066 P3)"
type: experiment
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# EXP-0071 — Does minimizing by component give smaller failures? (ADR-0066 P3)

## Question

`minimize` could not remove a held disk that had nothing to do with a failure, kept three replicas where one is
enough, and explained a disk held for 14 s by one held for 23.5 s. Does `passes=2` do better, and is it ever worse?

## Kind of result

**Simulated results.** Each candidate is one run of a model. A smaller scenario is easier to explain. It is not
closer to a real failure, and it is not a cause.

## Method

| Item | Value |
|---|---|
| Code | the commit that adds this record |
| Environment | Rust 1.97.0, release build, Linux x86_64 |
| Named case | `rust/scenarios/stop-not-saved-enlarged.json`: finding C1-1 with three replicas, three workers, a worker crash, a partition and two more held disks |
| All cases | Each distinct ComputeMesh scenario in `rust/` and `docs/06-experiments/data/` (205). The 72 that fail a check are minimized twice, with `passes=1` and `passes=2` |
| Data | `docs/06-experiments/data/exp-0071/minimize-passes.csv`, one row per failing scenario |

To repeat the named case:

```sh
rust/target/release/chronos minimize rust/scenarios/stop-not-saved-enlarged.json build/m passes=2
```

## Observations

**The enlarged C1-1.** `s1-replicas-stay-up` still fails in both results.

| | Given | `passes=1` | `passes=2` |
|---|---|---|---|
| Events | 14 | 10 | 6 |
| Replicas | 3 | 3 | 1 |
| Unrelated held disks | 2 | 2 | 0 |
| Longest hold, in ticks | 56 | 94 | 42 |
| Candidate runs | | 510 | 119 |

The 42 ticks say something: the stop waits for the disk twice, 5 s (20 ticks) each time, and the hold must outlast both.

**All 72 failing scenarios.**

| `passes=2` against `passes=1` | Less | Same | More |
|---|---|---|---|
| Events | 1 | 71 | 0 |
| Replicas | 21 | 51 | 0 |
| Tick of the last event | 71 | 0 | 1 |
| Candidate runs | 39 | 7 | 26 |

- `passes=1` made a hold longer than it was given in 2 scenarios, both of C1-1; `passes=2` in none.
- The last event came later in one scenario, `computemesh-power-sync-r01`: tick 59, not 39.
- Together, `passes=1` took 6,339 candidate runs and `passes=2` took 4,355.

**The default is unchanged.** Without `passes=`, every file and every printed line is the same as before, for all
228 `minimize` commands on the committed scenarios and a few bad inputs.

## What this does not show

- That the results are the smallest possible. Both searches are greedy and stop where no single step helps.
- Much about removing events. Most committed scenarios were written small, so only the enlarged one had anything to
  remove. It was made for this test by the author of the search.
- A crash of worker `n3` keeps three nodes, because nodes are not renamed.

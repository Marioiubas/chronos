---
title: "EXP-0107: Constellation's repair of T6 on Linux"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# EXP-0107: Constellation's repair of T6 on Linux

## Question

Does Constellation's repair of T6 ([second request](constellation-second-repair-request.md), [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md)) hold on Linux, and did it break anything that held in [EXP-0106](EXP-0106-constellation-repair-linux.md)?

**Yes, it holds, and nothing got worse.** In 436,742 random runs every device failure was told. From Chronos's side the pull request can be merged.

These are tests of the real program on one Linux machine, with scripted devices and the CPU backend. They are not simulated results, and no real GPU was used.

## What was tested

- Commit `f38e3d111df76e4ca9e20c4e5602845df4f098de`, one commit on top of `90d4f7e`. It is the head of [Marioiubas/constellation-phase0#2](https://github.com/Marioiubas/constellation-phase0/pull/2), which was not merged on 2026-12-31.
- Linux x86_64, Rust 1.100.1, Python 3.13.18. Constellation's CI uses Python 3.14.

## Results

| Check | Result |
|---|---|
| The four tests of the request | Pass; Constellation took them over unchanged |
| The whole workspace | 262 passed, 0 failed, 8 ignored |
| Formatting, clippy with warnings as errors, C examples | Clean, clean, all pass |
| Python tests | 59 passed, 3 skipped (two need Metal, one needs PyTorch) |
| The 39 frozen files of Phase 0 | All digests match |
| Real CPU backend with faults | All results right. Memory is held only in the 85 runs in which a device hung for good, as before |

Constellation reports 278 passed on a Mac. The difference is that some tests are built only there.

### Random runs

Each schedule draws a graph, one to three faults, and restores between the runs. In three of the four trials half of the runs may not use every device.

| | `90d4f7e` | `f38e3d1` |
|---|---|---|
| Runs | 135,702 | 436,742 |
| Restores in which the device failed again | 5,329 | 10,261 |
| Of these, answered "ok" | 5,329 | 0 |
| A device fault in a run, without quarantine | 1,090 | 0 |
| A device fault in a later run, not in the report | 851 | 0 |
| Another device failed during a restore, without quarantine | 662 | 0 |
| Too little memory from `free` at a later try, not in the report | 249 | 365 |
| Wrong result, or a device used that was not allowed | 0 | 0 |

The last line but one was left alone on purpose, and Constellation's documents now say so.

The column for `90d4f7e` is one trial and the other is four, so compare what is zero and not the sizes.

### Edge cases by hand

A device fails at the start of a run whose graph has a node that no output needs, or an output that is an input. All three such runs succeed and report the fault. The node that nobody needs is then not executed, as after a fault during a run.

## What Constellation decided

- `restore` returns the error, in Rust, C and Python.
- With a single device that has just failed, the run ends with `NoDevices`, and the message names the cause.
- `restore(A)` answers "ok" when only B fails. B is in quarantine, and only `quarantined()` shows it.
- Planning again before the run starts does not count as a recovery.
- A run that fails has no report, so there too only `quarantined()` shows the device.

A model of this commit has to follow these.

## Limits

- Scripted devices, small graphs and one machine. Finite random runs are evidence, not proof.
- The trial program is not committed. Its rules were written by the same agent that wrote the request.
- The CI of Constellation cannot be read from here.

## Data

[`new.txt`](data/exp-0107/new.txt), [`old.txt`](data/exp-0107/old.txt), [`cpu-and-allowed.txt`](data/exp-0107/cpu-and-allowed.txt), [`suite.txt`](data/exp-0107/suite.txt).

---
title: "EXP-0111 — Does Constellation's real executor do what was predicted? (ADR-0075, K4)"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# EXP-0111 — Does Constellation's real executor do what was predicted? (ADR-0075, K4)

## Question

[EXP-0110](EXP-0110-constellation-predictions.md) has 474 predictions for 246 fault schedules, at two commits of Constellation. They were pushed before any of these schedules ran on the real program. Does the real executor behave that way?

**Answer: yes, in all 9,890 runs.** There is no discrepancy and no run without a result.

- **At `f38e3d1`, after the repairs of T1 to T6, one check fails in seven schedules:** T7, as predicted. T7 is a gap in the documentation that Constellation's maintainer knows, and it is not dangerous. Nothing else fails.
- **At `0a79ab6`, before the repairs, the predicted failures are there:** 428 of 432, in 197 of 228 schedules. The other four cannot be seen, as EXP-0110 said before the runs, and are not counted as seen.
- **No new fault of Constellation was found.**

These are tests of the real executor on one Linux host with simulated or CPU devices. They are neither simulated results nor observations of a system in use. No real GPU took part. They say nothing about speed, count for no gate of Constellation, and accept nothing.

## Setup

| Item | Value |
|---|---|
| Runs | 2026-12-31, 15:45 to 15:49 UTC, a Linux container on x86-64 with 4 cores; the first two parts at the same time, the others one after another ([`times.txt`](data/exp-0111/runs/times.txt)) |
| Harness | Constellation `728e628`, as in the campaign files |
| Programs | Built from the two commits, with the digests of the campaign files |
| Predictions | Chronos `47acde3`, unchanged since; compared at `67cfc59`, clean tree |

```sh
# in Constellation; NAMES are the 228 scenarios that 0a79ab6 can run, or all 246
fault-schedule run --out RUNS --runs 10 --engine late NAMES     # a scripted device; also --engine cpu, the real CPU device
fault-schedule run --out RUNS --runs 10 --engine program --program constellation NAMES     # the command-line program
# in Chronos, in rust/
cargo test --release --test constellation_campaign     # compares all 9,890 again, and every call of the first runs
```

The campaign ran once, here and not in CI. No run was repeated or left out.

## Results

| Commit | Way | Runs | Agree | A predicted failure seen | Discrepancies | Not observable | Not exercised |
|---|---|---|---|---|---|---|---|
| `0a79ab6` | both device kinds | 4,560 | 63,760 | 8,560 | 0 | 2,020 | 12,180 |
| `f38e3d1` | both device kinds | 4,920 | 76,880 | 140 | 0 | 3,160 | 13,140 |
| `0a79ab6` | the program | 170 | 1,180 | 100 | 0 | 1,200 | 0 |
| `f38e3d1` | the program | 240 | 1,690 | 0 | 0 | 1,810 | 0 |

These count single results: outcomes, checks and measurements.

**How often each check was judged,** in schedules. The scripted device and the CPU device gave the same numbers, and so did all ten runs of each.

| | `k1` | `k2` | `k3` | `k4` | `k5` | `k6` | `k7` | `k8` | `k9` | `k10` |
|---|---|---|---|---|---|---|---|---|---|---|
| `0a79ab6`: holds | 209 | 217 | 160 | 31 | 134 | 121 | 144 | 18 | 60 | 48 |
| `0a79ab6`: fails | 0 | 11 | 0 | 141 | 64 | 73 | 22 | 31 | 86 | 0 |
| `0a79ab6`: nothing to judge | 16 | 0 | 65 | 56 | 0 | 0 | 62 | 179 | 51 | 180 |
| `0a79ab6`: not observable | 3 | 0 | 3 | 0 | 30 | 34 | 0 | 0 | 31 | 0 |
| `f38e3d1`: holds | 224 | 246 | 161 | 182 | 196 | 196 | 165 | 67 | 135 | 66 |
| `f38e3d1`: fails | 0 | 0 | 0 | 7 | 0 | 0 | 0 | 0 | 0 | 0 |
| `f38e3d1`: nothing to judge | 18 | 0 | 81 | 57 | 0 | 0 | 81 | 179 | 61 | 180 |
| `f38e3d1`: not observable | 4 | 0 | 4 | 0 | 50 | 50 | 0 | 0 | 50 | 0 |

The program's rows are in [`counts.csv`](data/exp-0111/counts.csv).

**The group with no placed fault** has eight schedules. In all of them everything holds, at both commits.

**"Not observable" is common, and the comparison passes over it.**

- **When a task ends without saying how its run went,** nobody knows which devices were in quarantine or what was to be reported. At `f38e3d1` that hides `k5`, `k6` and `k9` in 50 schedules. In 43 of them a task was killed; in the other seven none was, and a full disk or a folder that was not ready came in between.
- **Through the command-line program** only the files and the exit status can be seen. Seven checks are never judged there, and `k1` only where a result file exists.
- **Missing measurements are passed over too:** the number of runs that succeeded and failed is missing in 3 and 4 schedules, and for the program three to five of the eight measurements are.

## Is it too good?

A comparison that never objects may be blind. So three more things were tried.

**1. Every call to every device is as in the model.** For the scripted and the CPU device, all 9,480 runs were compared call by call: the same calls to the same devices with the same answers, in the same order. The campaign does not ask for that. Memory that is freed in a row is compared as a set, because its order is random in Constellation; it did differ between the ten runs of every schedule. The test `the_real_executor_makes_the_calls_of_the_model` repeats it for the first run of each. The model of the other commit makes different calls in 147 of 228 schedules, so this comparison can fail.

**2. The wrong predictions are noticed.** The runs of `f38e3d1` were compared with the predictions for `0a79ab6`: 17,300 discrepancies and 260 gaps, in 208 of 228 schedules. In the other 20 the two predictions say the same ([text](data/exp-0111/control-the-other-commits-predictions.txt)).

**3. A damaged executor is noticed.** Copies of Constellation at `f38e3d1` were damaged in one place each, and all 246 schedules ran once with the scripted device ([`damages.csv`](data/exp-0111/damages.csv)). The copies are deleted, and nothing of this went to Constellation.

| Damage to the real executor | Schedules that notice | Foretold by the damaged model |
|---|---|---|
| None, as a control | 0 | — |
| One recovery too few | 35 | 35 |
| One recovery too many | 40 | 40 |
| The queues are not emptied before memory is freed, first place | 111 | 111 |
| The same, both places | 126 | 126 |
| Memory is freed although old work is still out | 88 | 88 |
| `restore` never answers with an error | 10 | 10 |
| `restore` answers for any device | 1 | 1 |
| A device that fails before the run counts as a recovery | 1 | 1 |
| The report has two entries for one device | 6 | 6 |
| The report forgets what was done again | 2 | 2 |
| A temporary file stays | 17 | 17 |
| A fault is not reported | 148 | 158 |
| A failed device is not put in quarantine | 171 | 178 |
| A failed `free` at the very end is not told | 41 | 47 |
| The same queues, second place only | **0** | 0 |
| A failed wait for old work at the end of a run is not told | **0** | — |

- **In three lines of the table fewer notice than foretold.** The harness cannot see everything the model knows, for example what a killed task would have reported. The review of EXP-0110 had said so.
- **Nine more damages are in the file, and all are noticed.** Two gave the number the model foretold (6 and 6), and two have no counterpart there. The other five did not give it: a failed device is used again (33, foretold 160), a device in quarantine is used (10, foretold 88), a wait that fails while old work is cleared up is not told (8, foretold 21), and `result.json` or `report.txt` is not cleared (67 each, foretold 39 and 32). The damage was made in another place than in the model, or works differently there. The causes were not looked into.
- **In five damages every schedule that notices is "inconclusive":** the harness says that the run is not the one that was asked for. That is no agreement, but it is no failed check either.
- **The two damages that nobody notices** seem to change nothing. The queues are empty already when the second place is reached. And a device whose work was given up on is in quarantine already, so its failure is no news. That is from reading the source, not from a trial.

## What this does not say

- **Not 9,890 separate pieces of evidence.** All ten runs of a schedule gave the same, so it is one result for each schedule, commit and way.
- **Not that each repair is needed in many schedules.** Some are held by one or two.
- **Not that the executor has no fault.** The model was built from the source of these two commits. A mistake that a reader of the source would also make can hide in both.
- **Not that every pass at `f38e3d1` could have failed.** Of its 1,638 passes, 401 are of a check that fails in the same schedule at `0a79ab6`. For the others, these runs do not show it.
- Not tested: real GPUs, speed, how Constellation chooses devices, several threads on one runtime, arithmetic, power loss.
- **Not reviewed yet by anyone else.** That is part of K5.

## Data

In `data/exp-0111/`:

- `observations/`: what the harness saw, all 9,890 runs, one file for ten runs.
- `results/`: the four comparisons. The tables with one line for each single result (30 MB) are not kept; the test makes them again.
- `calls/`: every call to every device, for the first run of each schedule.
- `records.tar.gz`: the full record of all runs.
- `runs/`: what the harness printed, and the times.

## AI assistance

Claude ran the campaign, compared the results, damaged the copies and wrote this record. The student should be able to explain why a perfect agreement needs its own controls, what "not observable" hides, and why ten equal runs are not ten pieces of evidence.

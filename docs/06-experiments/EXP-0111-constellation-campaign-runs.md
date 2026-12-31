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

> **Corrected on 2026-12-31, after an [independent AI review](ai-review-constellation-campaign-runs.md).** It found the data sound and the record too strong. Two statements were wrong: that two damages "seem to change nothing", and that "inconclusive" runs have no failed check. The rules of `k4`, the prices of the harness and what no schedule can see were not named. All of this is corrected or added below. No run, prediction or verdict changed.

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

**`k4` has another rule at each commit,** because T1 was repaired in Constellation's documents and not in its code. At `0a79ab6` a failed device may not be freed in that run; at `f38e3d1` it may, once none of its work is out. With the rule of `f38e3d1` for both, `k4` fails in 19 schedules before and 7 after, not 141 and 7. Most of the difference is the rule.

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
- **Nine more damages are in the file, and all are noticed.** Two gave the number the model foretold (6 and 6), and two have no counterpart there. The other five did not give it: a failed device is used again (33, foretold 160), a device in quarantine is used (10, foretold 88), a wait that fails while old work is cleared up is not told (8, foretold 21), and `result.json` or `report.txt` is not cleared (67 each, foretold 39 and 32). The review found the causes:
  - The first two are the harness's prices, [below](#the-prices-help-the-executor).
  - The model's damage for the late wait is three damages in one. The three together give 21 in the real executor too.
  - Without the clearing, the harness calls every task run inconclusive, whether it did harm or not.
- **In five damages every schedule that notices is "inconclusive":** the harness says that the run is not the one that was asked for. For the two files that is all. In the other three (a failed device, one in quarantine or one that is not allowed is used) checks failed as well, in every one of these schedules.
- **The two damages that nobody notices do harm,** but only after an error that is no device's fault, which the scenarios cannot place. Then the first frees memory that work still uses (`k2`), and the second hides a device fault (`k5`). The undamaged executor passes both.

## The prices help the executor

The harness gives each operation a price on each device, so that it runs where the scenario wants it. It takes failed, quarantined and forbidden devices out first. **So an executor that forgets to avoid a failed device mostly looks right, because that device is never the cheapest.** Most passes of `k7` could not have failed.

All 246 schedules therefore ran once more with prices that know nothing of faults ([text](data/exp-0112/after-the-review/trials.txt)). This is not part of the campaign.

| | Prices of the campaign | Prices that know nothing |
|---|---|---|
| Undamaged: schedules that fail a check | 7 (T7) | the same 7 |
| A failed device is used again: schedules that notice | 33 | 167 |
| A device in quarantine is used: schedules in which `k7` fails | 10 | 86 |

So Constellation does avoid such devices by itself. With those prices 55 schedules do not run as their scenario says, so they cannot simply replace the others.

## What this does not say

- **Not 9,890 separate pieces of evidence.** All ten runs of a schedule gave the same, so it is one result for each schedule and commit. The scripted and the CPU device gave the same calls in all 474 pairs, because the harness answers a fault before the device sees it. That makes about 480 different results.
- **Not that each repair is needed in many schedules.** Some are held by one or two, and six parts of them by none: a failed wait for old work at the end of a run, keeping a device that failed before the run out of later plans, clearing old files (the harness and the program do it twice), NaN in an output, and calibration.
- **Not that the executor has no fault.** The model was built from the source of these two commits. A mistake that a reader of the source would also make can hide in both.
- **Not that every pass at `f38e3d1` could have failed.** Of its 1,638 passes, 401 are of a check that fails in the same schedule at `0a79ab6`, and only 282 if `k4` has one rule for both. For the others, these runs do not show it.
- **Not that every safeguard was needed.** Each of these can be taken out, and none of the 246 schedules notices: the generation guard against late results, every time limit, and the protection of a calculation's own output. The first two are noticed by Constellation's own tests. The last one is noticed by nobody, and without it results can be wrong even without a fault.
- **Not that every placed fault matters.** The review took out each of 625 faults, and 104 made no difference to the result.
- **Not which program ran.** The harness does not record it. The test copies the digest from the campaign file, so that comparison cannot fail, and the sentence about it in `results/` is wrong here.
- Not tested: an error that is no device's fault, real GPUs, speed, how Constellation chooses devices, several threads on one runtime, arithmetic, power loss.
- No person has reviewed it. An AI agent has, see above.

## Data

In `data/exp-0111/`:

- `observations/`: what the harness saw, all 9,890 runs, one file for ten runs.
- `results/`: the four comparisons. The tables with one line for each single result (30 MB) are not kept; the test makes them again.
- `calls/`: every call to every device, for the first run of each schedule.
- `records.tar.gz`: the full record of all runs.
- `runs/`: what the harness printed, and the times.

## AI assistance

Claude ran the campaign, compared the results, damaged the copies and wrote this record. The student should be able to explain why a perfect agreement needs its own controls, what "not observable" hides, and why ten equal runs are not ten pieces of evidence.

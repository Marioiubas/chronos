---
title: "EXP-0112 — What came of the Constellation campaign (ADR-0075, K5)"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# EXP-0112 — What came of the Constellation campaign (ADR-0075, K5)

## Question

In [EXP-0111](EXP-0111-constellation-campaign-runs.md) all 9,890 runs were as predicted. What is left for Constellation, and how much does that agreement show?

- **There was no discrepancy to explain, and no new fault was found.** One known gap is open, T7. It is a gap in the documents (kind 4 of [ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) §7), and not dangerous.
- **An [independent AI review](ai-review-constellation-campaign-runs.md) supports the runs** and says that they prove clearly less than EXP-0111 claimed. EXP-0111 is corrected.
- **The review led to four places that no test holds,** neither these schedules nor Constellation's own tests. The code is right there today. One matters: without it, results can be wrong even when nothing fails.
- **Nine small examples are in the regression corpus** as `CN-1` to `CN-9`.
- **The [report](constellation-campaign-report.md) for the maintainer** is ready to paste.

All runs here are tests of the real executor on one Linux host with simulated or CPU devices. They are no observations of a system in use, count for no gate of Constellation, and accept nothing.

## The failures, as small as they can be

`chronos minimize` was used on 439 failures of the campaign, and the smallest for each cause was written as a scenario of its own. Their 18 predictions were pushed (`5828aaa`) before any of them ran on the real program. They do not depend on the seed or on how long a calculation takes: 720 variants gave the same.

**All 360 runs agree:** ten each, at both commits, with the scripted and with the CPU device. The calls to every device are those of the model too.

| Entry | What goes wrong at `0a79ab6` | Check | Cause | At `f38e3d1` |
|---|---|---|---|---|
| `CN-1` | A device that failed has its memory freed in the same run, which the documents ruled out | `k4` | T1 | Holds, because the documents changed. The calls are the same |
| `CN-2` | A device that is only out of memory twice is put in quarantine | `k5` | T2 | Holds |
| `CN-3` | Freeing memory fails, nobody is told, and it is never freed | `k6` | T3 | Holds |
| `CN-4` | An infinite result is written as `null` into a file that says `ok` | `k8` | T4 | Holds |
| `CN-5` | A task that fails leaves an older result, which says `ok` | `k8` | T5 | Holds |
| `CN-6` | A device fails again during `restore`, and `restore` says that all is well | `k5` | T6 | Holds |
| `CN-7` | A restored device fails again while older work is out, and the memory of the new run is freed at once | `k4` | T7 | **Still fails** |
| `CN-8` | A wait for old work is out of memory, and that is taken for its end | `k2` | Found by Constellation | Holds |
| `CN-9` | There is no room for `report.txt`, and `result.json` still says `ok` | `k8` | Found by Constellation | Holds |

- **`CN-7` also fails at `0a79ab6`,** together with `k5`. Its entry names `f38e3d1` as affected and no version as repaired.
- **`k8` was not promised at `0a79ab6`.** The model asks it there without counting a failure, as with `NS-3` to `NS-5`.
- **`CN-4` has a second task that is not needed to fail.** Without it, the repaired version has nothing to judge.
- **T2 to T6 and both others are repaired by code,** at `90d4f7e` or `f38e3d1`. A commit holds several repairs, so a pass after it is not proof for one line.

## What no test holds

The reviewer took safeguards out of a copy of the executor, one at a time. I repeated those that no schedule noticed, except the clearing of old files, which is done twice, and ran Constellation's own tests against them ([all results](data/exp-0112/after-the-review/trials.txt)). Those tests notice seven of thirteen. Two more are covered by another guard. Four are left:

| Taken out | What can happen | How it shows |
|---|---|---|
| The memory of a calculation's own output is protected while the calculation runs | **Wrong results, without any fault.** Memory is written again while an earlier calculation may still write to it | Needs an operation whose result nobody uses: [`no-fault-unneeded`](data/exp-0112/after-the-review/no-fault-unneeded.json) |
| A failed wait for old work at the end of a run is told | A device with a fault is not put in quarantine | Needs an error that is no device's fault while other work runs |
| A device that failed before the run stays out of a later plan | A device in quarantine may be used | No schedule shows it yet |
| NaN in an output is refused | A result file may say `ok` with a value that JSON cannot hold | Needs an operation that makes a NaN |

**Constellation at `f38e3d1` has all four and behaves right.** This is about what would not be noticed if someone removed one. Whether to add tests is for its maintainer.

## Reproduce

```sh
chronos corpus-check rust/corpus                                     # 25 of 25 entries behave as recorded
cargo test --release --test constellation_campaign the_small_failures_are_as_recorded        # in rust/
# in Constellation, on fault-schedule-harness at 728e628
fault-schedule run --out RUNS --runs 10 --engine late CHRONOS/rust/differential/constellation-exec-small/*.json     # also --engine cpu
```

## Limits

- **Everything in the review stays true.** Above all: the harness's prices help the executor avoid failed devices, and the schedules cannot show every safeguard.
- **The nine are known failures.** They keep what was found and say nothing new about the executor.
- **The trials after the review ran once each,** with the scripted device, on copies that are deleted. The maintainer can repeat them from the descriptions.
- **`corpus-check` tests Chronos's models.** Only tests in Constellation can show that it stays repaired.
- **The review saw neither this record nor the trials made after it.** Constellation's maintainer has not reviewed anything yet, and no person has.

## Data

In `data/exp-0112/`: `predictions/`, `observations/`, `differentials/`, `calls/` (first run of each), `runs/` (what the harness printed) and `after-the-review/`.

## AI assistance

Claude made the small scenarios, ran them, repeated the reviewer's trials and wrote this record. Another AI agent reviewed the campaign. The student should be able to explain why 9,890 runs without a surprise do not show that every safeguard works, and why the harness's prices could hide a missing one.

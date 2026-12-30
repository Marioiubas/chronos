---
title: "EXP-0106 — Do Constellation's repairs of T1 to T5 hold on Linux? (ADR-0075)"
type: experiment
status: verified
created: 2026-12-30
updated: 2026-12-30
tags: [chronos]
---

# EXP-0106 — Do Constellation's repairs of T1 to T5 hold on Linux? (ADR-0075)

## Question

Constellation repaired the five faults of the [repair request](constellation-repair-request.md). Do the repairs hold on Linux, and did they break anything?

**Answer: all five hold, and nothing that was tried got worse.** With one fault on one device, every rule that was checked is kept. One small gap is left, T6: if a device fails again while a later run or a restore clears up after an old fault, nobody is told.

## Kinds of result

Implementation tests: Constellation's own suite, and trials on the real executor with a scripted device. Nothing here is a simulated result, campaign evidence, a test on a real GPU or an observation of production.

## Versions

| Item | Value |
|---|---|
| Before | `0a79ab6d9687f99741bb6ffa5a01f73dfde3a4a3`, `runtime-rust` |
| Tested | `90d4f7e5b10c99b82ad5df9fed102267c5b7338a`, one commit on top of it, [pull request 2](https://github.com/Marioiubas/constellation-phase0/pull/2), not merged |
| Machine | Linux x86_64 container, 4 cores, no GPU. Rust 1.100.1, the version that Constellation's CI uses |

## Constellation's own checks, run here

| Check | Result |
|---|---|
| The whole workspace, with the seven tests of the request added once more as they were sent | 260 passed, 0 failed, 8 ignored ([`suite.txt`](data/exp-0106/suite.txt)) |
| The seven tests of the request | 7 of 7 pass. At `0a79ab6` six failed and the guard passed |
| Format, and clippy with warnings as errors | clean |
| The C examples | all pass |
| The frozen files of Phase 0 | 39 of 39 digests match, and no such file changed |

The copies of the tests in Constellation have the checks that were sent. Only names, comments and one lint note differ. Its CI was not looked up, because this session cannot read it.

## T2 and T3: random faults

The scripted device of ADR-0075 got one more fault, a `wait` that itself fails, and the trial got new rules: a device is in quarantine if and only if it had a device fault; each fault is in the report once; `sticky` agrees with the quarantine; and no memory is held once everything is well again. The old rules stay: the right result, and no memory touched while unfinished work may use it. The last run of each group has no faults and must be right.

| Version | Runs | Faults | What was broken |
|---|---|---|---|
| `0a79ab6` | 26,971 | one | Device fault ignored 2,404 times; memory never freed 2,841; out of memory led to quarantine 25; **memory freed while in use 153** |
| `90d4f7e` | 27,081 | one | **Nothing** |
| `90d4f7e` | 24,404 | three | Device fault without quarantine 71 |
| `90d4f7e` | 84,660, in groups of four, with restores between them | two | Device fault without quarantine 33, not in the report 13 |

In all 136,145 runs of the new version no result was wrong, no memory was touched too early, and none was lost.

- **The old version did have a memory fault,** which ADR-0075 did not find: if `wait` itself reports too little memory, the memory was freed although the work was still queued. Constellation found and repaired it. It says that none of its backends returns this.
- **The 71:** `free` first reports too little memory and later, in the same run, a device error. No such device is known, and nothing goes wrong except the missing quarantine.
- **The 33 and 13 are T6,** see below. To check that, a copy of the code counted each failed later try. In 198,828 more runs such a try had failed in all cases that broke a rule, except 22 of the kind just described.
- **943 runs on the real CPU backend** with Constellation's own fault injection gave the right result, and the counts are the same before and after the repair. In 82 of them a device hung for good, and its memory was kept, which is correct.
- **9,560 runs with a limited set of devices:** no device outside the set was used.

Output: the files `new-*.txt`, `old-one-fault.txt` and `cpu-and-allowed.txt` in [the data folder](data/exp-0106/new-one-fault.txt). A number after "Fault" is the call that fails.

## T4 and T5: the files of a task, with the real program

- **A result with infinity** now gives `ok: false`, an error that names the output, the exit status 1, and a file that can be read.
- **Bad inputs, or no usable backend,** in a folder with an older success: exit status 1, and the folder is empty afterwards.
- **A full disk,** tried with three amounts of room: exit status 1, no `result.json`, no temporary file.
- **A kill at each of eight file operations,** with an older success in the folder ([`kills.txt`](data/exp-0106/kills.txt)): seven leave no `result.json`. The eighth comes before anything was removed, so the older file is still there. No program can prevent that, and the task does not exit with 0. Two of the eight leave a temporary file. The kills that were meant for `write` and `close` did not strike.

## T1: the documents

The three places now say what the code does: never synchronized or written again in that run, and freed only when none of its work is outstanding.

## What is left

**T6, small.** A device fails, and some of its work or memory is left over. An operator restores it, or the next run begins, and the executor waits for the old work and frees the old memory. If the device fails again there, nobody is told: no quarantine, nothing in the report, and `restore` answers "ok". Results stay right and the memory is tried again later. It is not new; the repair only made it easier to see, because more memory is now kept for later. `ARCHITECTURE.md` says that "a device fault returned by `free` quarantines the device like any other". One sentence there about later tries would do.

**A sentence that says too much.** The contract of `Device` says that any error of `wait` itself keeps the memory. The code does so for a device error, a timeout and too little memory. Any other error means to it that the work is unknown, and it frees the memory. The comments in the code say this correctly.

Neither has to be repaired before the merge. **Added the same day:** the owner wants T6 repaired first. It is in a [second request](constellation-second-repair-request.md) with four tests. In restores T6 is not rare once a device fails again: all 1,464 such restores answered "ok".

## Runs that do not count

- **The first run of the suite filled the disk of this machine,** and three C tests failed because of that. It was repeated from the start with smaller build output.
- **The first version of the new rules was wrong in two places.** It took a failed calculation with an invalid argument for no device fault, and it let `wait` and `free` answer "invalid argument" for work that was still there, which the contract does not allow. The numbers above are from after the correction.

## Limits

- One machine, no GPU, small operations of 16 values. A scripted device can show a fault but not prove that a real driver has none.
- Constellation names a limit itself: with CUDA, HIP and Level Zero a second try cannot free the memory. That was not tried here.
- The change in calibration was only checked by Constellation's own test.
- The trial program is not committed. The harness of K2 replaces it.

## AI assistance

Claude Code read the change, ran the checks and wrote this. No other agent has reviewed it. The repair is by Constellation's own session.

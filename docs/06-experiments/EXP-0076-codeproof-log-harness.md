---
title: "EXP-0076 — Does a harness on real CodeProof processes reproduce the log trials, and does it notice its own mistakes? (ADR-0069 L2)"
type: experiment
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# EXP-0076 — Does a harness on real CodeProof processes reproduce the log trials, and does it notice its own mistakes? (ADR-0069 L2)

## Question

The trials of [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md) were made by hand. Can a program repeat T1, T2 and T4 in CI? And if a kill
or a pause lands on another step than the one named, does the harness notice?

**Implementation tests** of CodeProof on one host. They say nothing about how often such events occur, and they accept nothing.

## Setup

- **Harness:** draft [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63), `tests/chronos-log/` at
  `699aa1c9f7bdc255d13df0b7057c1ad1e5d71309`. Python and a small C library. Nothing in `src/` changes.
- **Target:** CodeProof at `17f32201b9972f4e4c2ec7331f5786f0f3831b12` (1.0.0-rc.5), built from source, for research only.
- **How a fault is placed:** the library is loaded into each process. It recognises the steps by the file and the bytes, and strikes at the
  named one. The kill is a real `SIGKILL`.
- **How that is checked:** `strace` watches each process that a fault can strike. The harness reads the steps from its record a second time.
  Both must agree. Some order of all events must also give exactly the bytes in the log.
- **Scenarios:** the ten that a trial had shown in full. The other 23 were not run.

## Results

**The harness notices its own mistakes.** `check_harness.py` passes all 83 checks, here and in CI.

| Checks | Number |
|---|---|
| A kill or a pause at every step of one command, each striking where it was named | 42 |
| A fault that strikes elsewhere than the library says, or not at all: each noticed | 8 |
| Records of an honest run, changed afterwards: each noticed | 4 |
| Each check `l1` to `l7b` on made-up events | 22 |
| Set-up: keys, layers, a gate without a log, the same commands without library and `strace` | 7 |

**The trials are reproduced.** Three runs of each scenario in CI, three more here, and all 60 count.

| Scenario | Trial | Outcome in every run | Failed checks |
|---|---|---|---|
| `clock-back` | T1 | `1:0 2:0 3:1 4:2 5:1 log:INVALID 0,1` | `l3` |
| `gate-after-clock-back` | T1 | `1:0 2:0 3:2 log:INVALID 0,1` | `l3` |
| `killed-before-newline` | T2 | `1:0 2:killed 3:0 4:0 5:2 6:2 log:unreadable 0,1,2` | `l1`, `l3`, `l4` |
| `half-entry` | T3 | `1:0 2:killed 3:2 4:2 log:unreadable 0` | `l4` |
| `two-takeovers` | T4 | `1:0 2:killed 3:0 4:0 5:1 log:INVALID 0,1,1` | `l2`, `l3` |
| `empty-lock`, `unreadable-lock`, `gate-cannot-lock` | T5 | `1:0 2:killed 3:2 4:0 log:valid 0` | `l4` |
| `control-two-appends` | control | `1:0 2:0 3:0 log:valid 0,1` | none |
| `control-same-delays` | control | `1:0 2:0 3:0 4:0 log:valid 0,1,2` | none |

An outcome gives each command's exit status, what the real `verify-log` says at the end, and the numbers of the entries.

**Against the predictions of [EXP-0075](EXP-0075-codeproof-log-predictions.md):** 480 verdicts on the CI runs, 321 agree, 33 reproduce a predicted
failure, 126 were not exercised, and none disagrees. **This is no new evidence for the model.** It was built from these trials. It shows
that the two sides read the same scenario in the same way.

## What went wrong on the way

- **A fault before the first read of a log that does not exist** did not strike. CodeProof looks for the file and never opens it. The
  placement checks found this.
- **The library crashed CodeProof** once, on a call without a path. The runs ended as inconclusive, as they should.
- **CodeProof's self-check failed here at first.** Its tests need the `sqlite3` program, which this container lacked. With it, the check passes.

## Data

In [`data/exp-0076/`](data/exp-0076/): the 30 observations from CI, their comparisons, the output of both programs, what was built, and the
artifact's digest. The artifact has every log, trace and exit status and is kept until 2027-03-23. No private key is in either.

```sh
tests/chronos-log/build.sh BUILD
tests/chronos-log/check_harness.py BUILD OUT
tests/chronos-log/harness.py BUILD OUT --runs 3
```

## Limits

- **Linux x86-64 only**, a local file system, one host.
- **The binary differs between CI and here:** `ddb009e0…` and `ca910e10…`, from the same source and compiler. Both gave the same results. The campaign
  file has to name one digest, so CI must first be seen to build the same one twice.
- **The library knows this binary's system calls.** After a change of the pin, `check_harness.py` has to pass again.
- **`l5`, `l7` and `l7b` have not been exercised on the real program.** Only made-up events tested them. The scenarios for them wait for the campaign.
- **One author wrote the model, the harness and both sets of checks.** An independent review is outstanding.

## AI assistance

Claude wrote the harness, its checks and this record. The student should be able to explain why the witness must not use the library's own notes,
and why agreement on known results proves so little.

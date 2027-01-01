---
title: "EXP-0121 — Do CodeProof's repairs of its log hold? (ADR-0077)"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos, experiment]
---

# EXP-0121 — Do CodeProof's repairs of its log hold? (ADR-0077)

## Question

[EXP-0077](EXP-0077-codeproof-log-campaign.md) broke the decision log of CodeProof 1.0.0-rc.5 in four ways, each by commands that reported success. CodeProof says that
1.0.0-rc.8 repairs them. Does the newest release, 1.0.0-rc.14, keep what its documents now promise?

**Answer.** Yes, in every run that could be judged: 819 of 820. No verdict differs from its prediction, and no promise is broken. Without any delay, 2,500 takeovers of a dead
writer's lock damaged no log. At rc.5 it was 17 of 1,500. **The four repairs hold.**

**But the campaign missed one broken promise, and an [independent AI review](ai-review-codeproof-log-repaired.md) found it:** a killed writer's lock does stop others on the same host when `HOSTNAME` differs
between them. Nothing is lost or damaged. This page is corrected after that review.

**Implementation tests** of CodeProof on one host. They do not show that the log is safe under every schedule, and they accept nothing.

## Setup

- **Plan:** the [campaign file](../../rust/campaigns/codeproof-1.0.0-rc.14-log.json), committed in Chronos `8d63bab` before the first run. The model and the predictions
  ([EXP-0120](EXP-0120-codeproof-repaired-log-model.md)) were committed before it, in `03f99cf`.
- **Target:** CodeProof `8cf309c6cac0bf36a20a95d7cdd84220ee82aae3` (1.0.0-rc.14), a research pin. Binary `f4e34cfd…`, built here from that commit.
- **Harness:** `tests/chronos-log-rc14/` at `245fec40`, in draft [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63). Its own 135 checks passed.
- **Runs:** started 2027-01-01T21:18:54Z on this session's Linux machine, ten runs of each of 82 scenarios, eight at a time. One campaign, no repeats.

## Results

| | Runs | Verdicts | Agree | Predicted failure reproduced | Not exercised | Not observable | Discrepancies |
|---|---|---|---|---|---|---|---|
| All 82 scenarios | 819 of 820 | 15,561 | 10,706 | 30 | 4,825 | 0 | 0 |

**The four causes of [EXP-0078](EXP-0078-codeproof-log-triage.md), with the same commands and faults:**

| Cause | Scenario | 1.0.0-rc.5, 10 runs | 1.0.0-rc.14, 10 runs |
|---|---|---|---|
| 1. Two writers take over one dead lock | `two-takeovers` | `INVALID`, two entries with number 1 | Valid. Both entries are there |
| 2. A missing newline is not noticed | `killed-before-write-newline` (at rc.5 `killed-before-newline`, which left the same log) | Two entries in one line, unreadable | Valid. The next entry starts a line of its own |
| 3. The clock went back | `clock-back` | `INVALID`, and the command exited 0 | The append is refused (exit 2) and the log stays as it was |
| 4. Serials are not checked again under the lock | `floors-two-gates` | Serial 4 logged after serial 5 | The older gate is refused |

`killed-before-newline` ran on rc.14 as well and says nothing about cause 2 there. An entry and its newline are one write now, so a kill after that write finds the newline already in the file.

**The one failure is predicted and documented.** In `half-entry`, `half-entry-gate` and `half-first-entry` a writer dies with half an entry written. Nobody can append after that until somebody repairs
the log by hand (`l11`, 30 of 30 runs). CodeProof's documents say so, so this is no broken promise. Every later command says that it refuses.

**Checks that were really exercised:** `l2` in all 819 runs, `l1` and `l3` in 809, `l9` in 419, `l6` in 360, `l10` in 320, `l8` in 268, `l7` and `l7b` in 110 each, and **`l5`, the revoked key, in only 30.** "Exercised" means that the check had something to look at. Two writers really met at one lock in 21 of the 82 scenarios, 140 runs. In the other runs `l2` could hardly fail.

**Takeovers without any delay and without the harness's library,** as written down before the runs:

| How | Trials | Damaged logs | At 1.0.0-rc.5 |
|---|---|---|---|
| `together`: the writer is dead, then two appends start | 1,000 | 0 | 17 of 1,500 for these two together |
| `waiting`: two appends wait, then the writer is killed | 500 | 0 | |
| `repaired`: as `together`, with a lock file that rc.8 or later left | 1,000 | 0 | not applicable |

Every command exited 0. In the first two exactly one of the two writers said that it took over. In the third nobody has to.

## The run that could not be judged

`no-delay-nameless`, run 9: three writers wait for one lock file that names nobody and ask for the lock every 20 ms. The harness looks for one order of all steps that explains every result. Here two writers
asked within microseconds. The harness always puts the step that ended first first, and never goes back, so it got stuck.

Its exit codes and its log are like those of the other nine runs, and a search that does go back finds an order
([why.py](data/exp-0121/inconclusive/why.py.txt), [its output](data/exp-0121/inconclusive/why.txt)). **It still counts for nothing:** the rule was fixed before the runs. This is an error of the harness (kind 2 of
[ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) §7), and the campaign stays `incomplete`.

## Would the harness have seen a failure?

A program that keeps every promise looks the same to a good harness and to a blind one. So each repair was taken out of CodeProof's source, one at a time, in a copy that never left this machine:

- **All 12 changed programs are reported, in 14 controls, each by the check that should see it** ([controls.txt](data/exp-0121/controls/controls.txt), [the changes](data/exp-0121/controls/repairs-removed.patch.txt)).
- **These are the controls of the last of four rounds.** In the earlier ones two scenarios did not see the repair that was taken out, and I put others in their place: `killed-before-write-newline` for
  `killed-before-newline`, and `old-file-new-holder` for `claims-crossed`. So the passes of `claims-crossed` say little about the repair it was made for.
- Without the system's lock, `no-delay-takeovers` passed in its one run and `no-delay-appends` failed. Without pauses it is a race, so nothing was expected there.
- This found two blind spots of the harness before the campaign. It did not count a writer that goes on with a lock file which is no longer at its path, and it believed a take-back without looking at the log's size.

The comparison of `chronos campaign` is silent when a measurement is missing. A test now looks for every one of them itself. None is missing.

## Corpus

[CPL-1](../../rust/corpus/CPL-1.json) and [CPL-2](../../rust/corpus/CPL-2.json) have a fixed side. Causes 3 and 4 are new entries, [CPL-3](../../rust/corpus/CPL-3.json) and [CPL-4](../../rust/corpus/CPL-4.json). They were
"questions" at rc.5, and CodeProof answered them by changing the program and its documents. All four name CodeProof's own regression tests, which came with the repair in
[`3ff9c64`](https://github.com/Marioiubas/codeproof/commit/3ff9c64002dc772de00955c78332da1eb6354dc4).

## Found by the review, and repeated here

| | What happens | Repeated |
|---|---|---|
| **A promise that does not hold** | `OPERATIONS.md` says: "One that a killed writer left behind stops nobody on the same host." The host in a lock file is the variable `HOSTNAME`, and only without it the name of the machine. A writer with another value waits its whole time, exits 2 and blames another host, until somebody removes the file by hand | 30 of 30 with different values, and 0 of 20 with equal ones ([script](data/exp-0121/after-review/host-name-trials.sh), [output](data/exp-0121/after-review/host-name-trials.txt)) |
| **No written promise, but worth knowing** | `audit checkpoint` takes no lock. It can sign an entry that is taken back a moment later, because the disk reports an error. From then on the log counts as tampered with | 3 of 3, with a made-up error of the disk ([output](data/exp-0121/after-review/checkpoint.txt), the reviewer's script) |

Neither was in a scenario, so neither changes a verdict of the campaign. They are demonstrations on rc.14. Both are in the [report for CodeProof](codeproof-log-repaired-report.md). Chronos proposes no patch.

## Data

In [`data/exp-0121/`](data/exp-0121/campaign.out.txt): the 820 observations, the report of `campaign`, what was built, the trials, the controls, and the raw files of the first run of each scenario. The raw files of the
other runs were too large to keep. No private key is in any of them.

```sh
rust/target/release/chronos campaign rust/campaigns/codeproof-1.0.0-rc.14-log.json docs/06-experiments/data/exp-0121 OUT
```

## Limits

- **Linux x86-64 only**, one local file system, one machine. Nothing here covers macOS, Windows, several hosts or a power cut.
- **One commit.** rc.8 to rc.13 and rc.15 did not run.
- **The places of the faults were chosen by the author of the model and the harness.** Agreement says most about those places.
- **A label is wrong in two scenario files,** and they may not change any more. `killed-before-newline` says "Known", but the trial by hand was of the state that `killed-before-write-newline` makes, which says "Not tried".
- **The harness is blind in three places,** as the review showed: `l10` looks only whether a decision file is there and not at what it holds; `l8` believes every message that something was left in the log; `l9` does not
  notice a takeover that succeeds too late. The reviewer compared all 458 decision files of the raw data with the logs. All are right.
- **Not covered:** host names, an older decision in the decision file, several gates with one decision file, gates that reject, and a log that somebody else changes.
- **Before the campaign** the harness's own checks had already placed kills, pauses and errors at every step of single commands. Some of the 76 scenarios "not run before" are close to those.
- A half write is half of the bytes. Interrupts and several names for one log were not tried.

## AI assistance

Claude wrote the model and the harness, made the runs and wrote this record. Another AI agent, which wrote neither side, [reviewed it](ai-review-codeproof-log-repaired.md). No person has. The student should be able to explain why a lock file's name is not the lock, and why a check that always passes needs a control.

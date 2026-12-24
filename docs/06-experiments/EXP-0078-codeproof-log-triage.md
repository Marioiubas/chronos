---
title: "EXP-0078 — What causes the failures of CodeProof's log, and how little do they need? (ADR-0069 L5)"
type: experiment
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# EXP-0078 — What causes the failures of CodeProof's log, and how little do they need? (ADR-0069 L5)

## Question

[EXP-0077](EXP-0077-codeproof-log-campaign.md) reproduced every predicted failure and found no discrepancy. How many causes are there? What is the
smallest case of each? Which of them are defects?

**Answer.** Five causes. Each needs two or three commands and at most three faults. Two break something CodeProof's documents promise or imply and are now in the
regression corpus. Three are questions to its maintainer. **The worst needs no delay at all:** the unchanged program damaged the log in 17 of 1,500 trials.

## Kinds of result

The minimal scenarios are first **simulated results**. The runs on CodeProof are **implementation tests** on one host. Nothing here is accepted.

## Triage

There is no discrepancy, so nothing had to be explained as an error of the model, the harness or a prediction. The failures themselves are sorted here. "Kind 4" is a
real defect or a gap in the documents ([ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) §7).

| Cause | Scenarios of the campaign | Checks | Proposed |
|---|---|---|---|
| Two writers take over one dead lock | `two-takeovers`, `takeover-after-newline`, `revoked-two-takeovers`, `takeovers-on-one-line`, `no-delay-takeovers` | `l2`, and with it `l1`, `l3`, `l5` | Kind 4, corpus [CPL-1](../../rust/corpus/CPL-1.json) |
| A missing newline is not noticed | `killed-before-newline`, `gate-joins-line` | `l1`, and with it `l3`, `l4`, `l6` | Kind 4, corpus [CPL-2](../../rust/corpus/CPL-2.json) |
| An append does not compare its time with the last entry | `clock-back`, `clock-corrected`, `gate-after-clock-back` | `l3` | Question |
| Serials are not checked again under the lock | `floors-two-gates`, `no-delay-gates` | `l7b` | Kind 4 (corrected; it was "Question"): the threat model states the rule without exception |
| Nothing repairs half an entry. The harness wrote the half itself; a failed write does it too (added) | `half-entry` | `l4` | Question |
| An empty or unreadable lock is never broken | `empty-lock`, `unreadable-lock`, `gate-cannot-lock` | `l4` | **Intended**: `docs/OPERATIONS.md` says so |

`l1`, `l2` and `l5` are promises of CodeProof's documents or follow from them. `l3`, `l4`, `l6` and `l7b` are Chronos's own expectations, so a failure there is only a
question. The corpus takes confirmed findings and leaves these out. **Which of the five are defects is for the maintainer to say.** This is an agent's proposal, not a review.

## Minimal counterexamples

`minimize` cut each failure down. Its gaps of one tick do not fit a real machine, so I kept the events it left and gave them the campaign's timing.

| Scenario | Commands | Faults | Failing check | Real runs |
|---|---|---|---|---|
| `min-clock-back` | 2 | 1 | `l3` | 10 of 10 |
| `min-killed-before-newline` | 2 | 1 | `l1` | 10 of 10 |
| `min-gate-joins-line` | 2 | 1 | `l6` | 10 of 10 |
| `min-half-entry` | 2 | 1 | `l4` | 10 of 10 |
| `min-floors-two-gates` | 2 | 1 | `l7b` | 10 of 10 |
| `min-dead-lock` | 3 | 3 | `l3` | inconclusive, see below |
| `min-dead-lock-revoked` | 3 | 3 | `l5` | inconclusive, see below |

- **Each fails for all of 1,000 seeds**, and stops failing for every seed tried when any one command or fault is left out. A test checks both.
- **Predictions were committed before the runs.** All 50 conclusive runs agree with them: 800 verdicts, no discrepancy.

**The harness cannot judge the last two.** CodeProof creates the log file before it writes. The harness expects no file until the first entry, so it finds no order of events that
fits and calls the run inconclusive. I first blamed the killed writer and moved the kill, but the paused writer creates the file as well. All 40 runs, of both versions,
stay on record and count for nothing. This is an error of the harness (kind 2). **Corrected after the [AI review](ai-review-codeproof-log.md):** the model has the same
error (kind 1). If the first append is killed before its entry, the model says that `verify-log` exits 2, and the real one exits 0. The campaign is not touched: its scenarios begin with an entry, and there the same race is
conclusive in 10 of 10 runs each.

## How often without delays

[`takeover-trials.sh`](data/exp-0078/takeover-trials.sh) starts the program as it is. No library is loaded, nothing watches it, and nothing is delayed.

| Start | Trials | Both took the lock over | Log damaged | Of these, unreadable |
|---|---|---|---|---|
| The writer is dead, then two appends start | 1,000 | 319 | **10** | 2 |
| Two appends wait for a live writer, then it is killed | 500 | 153 | **7** | 1 |

In all 1,500 trials both appends reported success. **About 1 in 100 is a number for this container and this script.** It is not a rate for CodeProof in use, where a writer must first die
and two others must meet its lock. It shows that the race is not only theoretical. (Corrected: it does not contradict the threat model's
"not reproduced in 300 trials", which happens about 3 times in 100 at this rate.) It does contradict my own words in codeproof#63 that long pauses are needed.

## Data

In [`data/exp-0078/`](data/exp-0078/): predictions, observations, comparisons, the 40 inconclusive runs, the trials and their script.

```sh
rust/target/release/chronos minimize rust/differential/codeproof-1.0.0-rc.5/half-entry.json build/m check=l4-next-writer-goes-on
tests/chronos-log/harness.py BUILD OUT --runs 10 rust/scenarios/codeproof-minimal/min-half-entry.json    # in CodeProof
rust/target/release/chronos corpus-check rust/corpus
bash docs/06-experiments/data/exp-0078/takeover-trials.sh PATH/TO/codeproof 1000 together
```

## Limits

- **Local runs only.** The 50 runs and the trials used a binary built here, `ca910e10…`, from the same source as CI's.
- **The lock in the trials was written by the script**, in CodeProof's format, for a process that was then killed.
- **"No longer fails" is shown in the model**, not on the real program.
- **Linux x86-64 only.** On Windows CodeProof never takes a lock over, so cause 1 should not exist there. That is read in the source, not run.
- **One author** wrote the model, the harness, the scenarios and this triage. An independent review is outstanding.

## AI assistance

Claude made the triage, the runs and this record. The student should be able to explain why reading a lock again before removing it does not close the race, and why a check that
is Chronos's own expectation cannot confirm a defect.

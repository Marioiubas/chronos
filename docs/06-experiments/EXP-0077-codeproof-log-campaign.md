---
title: "EXP-0077 — Does CodeProof's log behave as predicted in 330 real runs? (ADR-0069 L4)"
type: experiment
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# EXP-0077 — Does CodeProof's log behave as predicted in 330 real runs? (ADR-0069 L4)

## Question

[EXP-0075](EXP-0075-codeproof-log-predictions.md) predicts what CodeProof's log does in 33 scenarios. 23 of them had never run on the real program.
Does the program do what the model says?

**Answer.** Yes, in all 330 runs. No verdict differs from its prediction. So the failures the model predicted, among them a revoked key that is
relied on again and a gate whose decision is lost, happen in the real program. **One run damaged the log although the harness added no delay.**

**Implementation tests** of CodeProof on one host. They do not say how often such events occur, and they accept nothing.

## Setup

- **Plan:** the [campaign file](../../rust/campaigns/codeproof-1.0.0-rc.5-log.json), committed in Chronos `3044693` before the first run.
- **Target:** CodeProof `17f32201b9972f4e4c2ec7331f5786f0f3831b12` (1.0.0-rc.5), a research pin. Binary `ddb009e0…`, built by CI.
- **Harness:** `tests/chronos-log/` at `654e710`, in draft [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63).
- **Runs:** CI run [51508373273](https://github.com/Marioiubas/codeproof/actions/runs/51508373273) at `ad04ed0`, first attempt, 2026-12-24. That commit changes only the workflow. The
  job first compared the harness, the binary and the source with the campaign file, then ran the 84 checks of the harness.
- **One campaign, no repeats.** This was the first job, and it is the only one that counts.

## Corrections, 2026-12-24

From the [AI review](ai-review-codeproof-log.md). No run and no verdict changes.

- **20 scenarios were untried, not 23.** Three of the 23 say "Known in part".
- **"No discrepancy" holds for logs that already have an entry.** Before the first entry the model is wrong: CodeProof creates the file first.
- **The harness makes the half entry itself:** it writes half of the bytes and then kills the writer. That a real kill does this is an assumption. A failed write does it.
- **An "agree" is not always a check.** Of 3,868, 1,228 are checks that passed. The others are outcomes and measurements.
- **`l4` can miss a violation** when the clock went back. No scenario of this campaign has that case.

## Results

| | Runs | Verdicts | Agree | Predicted failure reproduced | Not exercised | Not observable | Discrepancies |
|---|---|---|---|---|---|---|---|
| 10 known scenarios | 100 | 1,600 | 1,070 | 110 | 420 | 0 | 0 |
| 23 untried scenarios | 230 | 3,680 | 2,798 | 132 | 750 | 0 | 0 |
| All | 330 | 5,280 | 3,868 | 242 | 1,170 | 0 | 0 |

No run failed or was inconclusive.

**Failures seen for the first time on the real program.** Each was predicted.

| Scenario | What happens | Failed checks | Runs |
|---|---|---|---|
| `gate-joins-line` | A gate writes after a dead writer's unfinished line. It exits 0, and its decision is no entry of the log | `l1`, `l3`, `l6` | 10 of 10 |
| `revoked-two-takeovers` | Two writers take over one dead lock. One revokes a key, the other then relies on it | `l2`, `l3`, `l5` | 10 of 10 |
| `takeovers-on-one-line` | Two takeovers and an unfinished line: an entry is lost and the log cannot be read | `l1`, `l2`, `l3` | 10 of 10 |
| `floors-two-gates` | A gate logs serial 4 after another logged 5. The log stays valid | `l7b` | 10 of 10 |
| `takeover-after-newline` | A second writer takes the lock while the first holds it. The log stays valid this time | `l2` | 10 of 10 |
| `clock-corrected` | A clock that ran ahead is set right, and the next append makes the log invalid | `l3` | 10 of 10 |

**The group without added delays.**

| Scenario | Outcome | Predicted |
|---|---|---|
| `no-delay-appends` | Valid in 10 of 10 | always valid |
| `no-delay-gates` | Valid in 10 of 10, and the serials out of order in 10 of 10 (`l7b`) | either order |
| `no-delay-takeovers` | Valid in 9 of 10, **`INVALID` in run 3** | either, four possible outcomes |

## The run that damaged the log

In `no-delay-takeovers` the harness kills one writer that holds the lock. Then it starts two appends together and holds neither back. In run 3:

| Time | Command 4 | Command 3 |
|---|---|---|
| 21 µs, 46 µs | reads the dead writer's lock again | reads the dead writer's lock again |
| 39 µs | removes it | |
| 51 µs | creates its own lock | |
| 349 µs | | removes the lock, now command 4's |
| 360 µs | | creates its own lock |
| 939 µs, 987 µs | reads the log | reads the log |
| 1,053 µs, 1,069 µs | writes an entry 1 | writes an entry 1 |

Both commands exit 0. `verify-log` then says `INVALID: entry 2: sequence number 1 (expected 2)`.

CodeProof's threat model names this case and says "not reproduced in 300 trials". It is now reproduced once in 10 runs. **That is no rate.** The
harness starts both commands at the same moment, and its library adds a little time to every step.

## What this does and does not show

- **The model is right about these scenarios.** 12 checks were predicted to fail in untried scenarios, and all 12 did, every time.
- **The three scenarios without delays say less.** Two of them were predicted to go either way, so they could hardly disagree.
- **Agreement is not approval.** Whether a behaviour is a defect is for CodeProof's maintainer. That is L5, which has not begun.

## Data

In [`data/exp-0077/`](data/exp-0077/): the 330 observations, the report of `campaign`, the output of both programs, what was built, and the raw files of
run 3. The CI artifact 17737577034 has the raw files of every run. Its SHA-256 is `91288aac…` and it is kept until 2027-03-24. No
private key is in either.

```sh
rust/target/release/chronos campaign rust/campaigns/codeproof-1.0.0-rc.5-log.json docs/06-experiments/data/exp-0077 OUT
```

A test repeats this comparison. Another changes the outcome of one run and sees `differs`.

## Limits

- **Linux x86-64 only**, a local file system, one host, one binary. Nothing here covers macOS or Windows.
- **The delays in the other 30 scenarios are placed on purpose.** They show what can happen, not how likely it is.
- **`l7` was never predicted to fail** and never did.
- **One author wrote the model, the scenarios and the harness.** An independent review is outstanding.

## AI assistance

Claude made the runs, the comparison and this record. The student should be able to explain why command 3 may remove a lock that is no longer the one it
read, and why one failure in ten runs is not a rate of ten percent.

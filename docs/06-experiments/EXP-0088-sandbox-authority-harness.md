---
title: "EXP-0088 — Does a harness on the real Sandbox show T1 to T6, T19 and T20? (ADR-0070, S2)"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# EXP-0088 — Does a harness on the real Sandbox show T1 to T6, T19 and T20? (ADR-0070, S2)

## Question

Until now the faults in Sandbox rested on trials by hand, whose scripts were never committed. Can a tool in Sandbox's own repository repeat them, notice when a fault does not strike where it should, and give results that Chronos can compare?

**Answer: yes, for these scenarios.** T1 to T6 fail before the repairs, T19 and T20 after the first group of repairs, and none of them after the second. 168 runs here and 166 on GitHub counted, and none disagrees with the model.

**This does not test the model.** Every scenario here was known before. It tests the harness. Unknown scenarios come in S3, with predictions committed first.

## Kinds of result

| Kind | What it is here |
|---|---|
| Implementation tests | The runs of the real `broker` and `brokerd` on Linux |
| Simulated results | The predictions of [EXP-0079](EXP-0079-sandbox-authority-model.md), [EXP-0085](EXP-0085-sandbox-merged-model.md) and [EXP-0087](EXP-0087-sandbox-row-on-model.md) |

Neither is campaign evidence or an observation of production. The three commits are research pins: they accept nothing.

## The harness

It is the draft [Sandbox pull request 34](https://github.com/Marioiubas/sandbox/pull/34), in `code/tests/chronos-authority/`. Nothing in Sandbox's own code changes. Its README says how it works and when a run counts.

| Part | What it does |
|---|---|
| `steps.c` | A small library, loaded into the real daemon. It recognises the daemon's steps on its log and state files. At the step a scenario names it kills the daemon, holds it up, or refuses the write |
| `harness.py` | Sends the commands with the real CLI, watches from outside, and writes one `chronos-observation/1` file per run |
| `check_harness.py` | Tests the harness: it lets faults strike wrongly on purpose, and alters what good runs left |

It never says whether a result is good, and it does not know the predictions. `chronos compare` sets the two side by side.

## Versions

| Item | Value |
|---|---|
| Sandbox before the repairs | `b5bd38c9d4ff192a63aa691b94394acd7ed85af7` |
| Sandbox after pull request 27 | `4ede5de73e5de67222cb72b639e5b8c7723c0d80` |
| Sandbox in pull request 33 | `169912a132ebc407c009d09f58603424196153e9`. What was merged as `1252ed7` differs from it only in tests, notes and the macOS sandbox |
| Harness | Sandbox `d563d3ee1a70430e909df70e1b2f7158549c3bb0`. On GitHub `be1aecf`, which differs only in that it does not repeat a spoiled run |
| Chronos | `579be16`, clean tree, Rust 1.97.0 |
| Here | Linux x86_64 container, 4 cores, as root |
| On GitHub | The workflow `chronos authority harness` of the pull request, Ubuntu, one job for each commit, [run 51939204171](https://github.com/Marioiubas/sandbox/actions/runs/51939204171) |

## Results

### Every scenario, three times

This is the result here. On GitHub the same checks failed, in each of the three runs too.

| Commit | Scenarios | Runs | Did not count | Checks that failed, in each of the three runs |
|---|---|---|---|---|
| `b5bd38c` | 12 | 36 | 0 | T1: `b2`. T2: `b2`. T3: `b3`, `b4`, `b7`. T4: `b8`. T5: `b10`. T6: `b1`, `b2` |
| `4ede5de` | 22 | 66 | 0 | T19: `b20`. T20: `b18`, `b20`. T5: `b10` |
| `169912a` | 22 | 68 | 2, repeated | T5: `b10` |

T5 still fails by the owner's decision: a revocation that cannot be recorded is reported as failed, and the attempt is ended all the same.

### Against the predictions

| Verdict | Here | GitHub |
|---|---|---|
| Agree | 2,232 | 2,200 |
| Reproduced: the model predicts that a check fails, and it does | 42 | 42 |
| Not exercised | 2,610 | 2,578 |
| **Discrepancy** | 0 | 0 |
| Not observable | 52 | 52 |

"Not observable" is what a run gives that did not count. GitHub has 64 verdicts fewer that agree or are not exercised, because its two spoiled runs were not repeated.

### When the machine stands still

**GitHub's job for `169912a` was red.** In 2 of its 66 runs the machine stood still, for 0.29 s and 0.40 s. Times mean nothing after that, so the harness rightly did not judge them, and then the job failed. That was a mistake of the job, not of Sandbox.
Since `d563d3e` such a run is repeated, at most twice, and the spoiled one is kept. The same happened here in 2 runs, and both repeats counted. If the machine keeps standing still, the job fails.

### Does the harness notice its own mistakes?

`check_harness.py` makes 99 checks. It ran twice at `4ede5de` and twice at `169912a` here, and once at each on GitHub. All passed.

| Checks | What must happen |
|---|---|
| Faults that strike elsewhere, too briefly, for too long, or not at all | The run does not count, for the right reason |
| 24 scenarios that are hard to judge | The run counts with the right result, or is refused for the right reason |
| Good runs, altered in one thing | The check that is meant for it fails, or the run is doubted. One right run that looks odd must not fail |

## The review, and what it changed

An AI agent that wrote neither side reviewed the harness twice ([record](ai-review-sandbox-harness.md)). Both times it found no wrong result in these scenarios. But S2 counts as failed if "a fault lands on another step than the one named and the harness
does not notice", and **with scenarios that were not committed yet it could bring that about.** So the harness was changed after each review, and everything above was run again after the last change. The second review also found that `b21` could rarely fail for a daemon that is right: a false alarm about Sandbox.

One more case came up while the review was answered. **In the model steps take time, and in the real program next to none.** A fault that is due just after one command's step then strikes the next command in one and not in the other.
The harness now refuses the known cases, and that list cannot be complete. Two commands in the same tick, or a revocation a tick or two after a start, can still come in another order than in the model. S3 must leave room between steps.

## What was learned about Sandbox

**While anyone has the audit log open, a daemon that restarts after a kill can miss its newest row.** The row is safe on the disk, but SQLite's index does not have it yet, and SQLite rebuilds the index only when nobody is connected. The harness itself was the one
who had it open. Sandbox promises nothing about a row whose command got no answer, so this is no fault. The cause was inferred from how SQLite works. The effect was measured: 3 of 3 runs with a connection, and none without. Sandbox's Build Log has it.

## Data

[`data/exp-0088/`](data/exp-0088/): `here/` and `github-be1aecf/` have one observation file for each run, the spoiled ones too, the comparisons as one table for each commit, the output of `check_harness.py`, and the hashes of what was built. `artifacts.tsv` names GitHub's artifacts, which go on 2027-01-25. The traces and logs of each run are not kept here.

## Limits

- **Linux only,** on one host. macOS was not run.
- **T21 is not here.** It happens at a step that is no system call, so the library cannot place a fault there.
- **The shape of the results was known.** One author wrote the model, the trials and the harness.
- **Ticks of 100 ms.** Anything faster than about a second counts as "soon".
- **The harness refuses by name** a second host, clock changes, approvals and lost answers. The model has them.
- The binaries are built without link-time optimisation.

## AI assistance

Claude wrote the harness and this record, and another AI agent reviewed the harness. No person has reviewed either. The student should be able to explain why a test tool needs tests of its own, why a run that did not happen as planned
must count as neither good nor bad, and how merely watching a database can change what a crash does.

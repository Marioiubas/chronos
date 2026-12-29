---
title: "EXP-0104 — Does the real NeuralSurgeon do what was predicted? (ADR-0073, N4)"
type: experiment
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# EXP-0104 — Does the real NeuralSurgeon do what was predicted? (ADR-0073, N4)

## Question

[EXP-0103](EXP-0103-neuralsurgeon-predictions.md) has 222 predictions for 163 scenarios that nobody had tried, at two commits of NeuralSurgeon. Does the real program behave that way?

**Answer: yes in 216 of the 222 cases, ten of ten runs each. In six it does not agree.**

- **At `afa2700`, after the repairs of T1 to T19, no check failed** in 1,630 runs.
- **At `6f4e202`, before them, 42 of the 43 predicted failures were seen,** in 31 of 32 scenarios.
- **No fault of NeuralSurgeon was found that was not predicted.**
- **The six cases come from four scenarios.** All of them are errors of the harness or of the simulator, and none is one of NeuralSurgeon. [EXP-0105](EXP-0105-neuralsurgeon-campaign-triage.md) confirmed that by trials. No prediction was changed.

**Both campaigns have the status `incomplete`,** because of 20 runs in which a check was silent. They do not count as agreement.

These are tests of the real program on one Linux host. They are neither simulated results nor observations of a system in use, and they accept nothing.

> **Corrected on 2026-12-29, after an [independent AI review](ai-review-neuralsurgeon-campaign-runs.md).** It found the numbers right and one sentence too strong. The sentence is corrected below, and "What an agreement does not say" is new. No run, prediction or verdict was changed.

## Setup

| Item | Value |
|---|---|
| Runs | 2026-12-29, 07:48 to 09:37 UTC, a Linux container on x86-64 with 4 cores, 4 runs at a time until 08:34 and then 2 |
| Harness | NeuralSurgeon `ba7369e`, as in the campaign files, clean |
| Program | Built from the two pins, with the digests of the campaign files ([`build-6f4e202.json`](data/exp-0104/build-6f4e202.json), [`build-afa2700.json`](data/exp-0104/build-afa2700.json)). Python 3.13.18, torch 2.16.0, CPU |
| Predictions | Chronos `96eb9b6`, pushed before the runs and unchanged since |
| Comparison | Chronos `96eb9b6`, clean tree, Rust 1.97.0 |

```sh
# in NeuralSurgeon; NAMES are the 59 scenarios without every-step-* for 6f4e202, and all 163 for afa2700
python tests/chronos-run/harness.py BUILD RUNS NAMES --scenarios CHRONOS/rust/differential/neuralsurgeon-run --any-pin --runs 10
# in Chronos
chronos campaign rust/campaigns/neuralsurgeon-run-afa2700.json docs/06-experiments/data/exp-0104/observations/afa2700 OUT
cargo test --release --test neuralsurgeon_campaign the_runs_are_as_recorded     # in rust/: compares all 2,220 again
```

The campaign ran once, here and not in CI. No run was repeated or left out.

## Results

| Commit | Runs | Count | Agree | A predicted failure seen | Discrepancies | Silent | Not exercised |
|---|---|---|---|---|---|---|---|
| `6f4e202` | 590 | 590 | 7,350 | 420 | **70** | 10 runs | 2,190 |
| `afa2700` | 1,630 | 1,630 | 22,890 | 0 | **10** | 10 runs | 6,440 |

Agreements, failures and discrepancies count single results: outcomes, checks and measurements. Two thirds of the agreements are measurements such as the number of steps trained.

**How often each check was judged,** in scenarios. Each has ten runs with the same result.

| | `n1` | `n2` | `n3` | `n4` | `n5` | `n6` | `n7` | `n8` |
|---|---|---|---|---|---|---|---|---|
| `6f4e202`: holds | 57 | 22 | 3 | 33 | 30 | 48 | 9 | 9 |
| `6f4e202`: fails | 2 | 16 | 0 | 14 | 6 | 2 | 1 | 1 |
| `6f4e202`: nothing to judge | 0 | 21 | 56 | 12 | 23 | 9 | 49 | 49 |
| `afa2700`: holds | 162 | 73 | 7 | 112 | 106 | 130 | 35 | 35 |
| `afa2700`: fails | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `afa2700`: nothing to judge | 1 | 90 | 156 | 51 | 57 | 33 | 128 | 128 |

`not_observable` was never the answer. So `n3` says little here, as EXP-0103 had expected.

**The group with no placed fault** has six scenarios. In two of them `n2` fails at `6f4e202`, as predicted: that is T1, the forgotten scheduler. At `afa2700` nothing fails.

## What does not agree

What caused each, with trials: [EXP-0105](EXP-0105-neuralsurgeon-campaign-triage.md).

| Scenario | Commit | Predicted | Seen | First look |
|---|---|---|---|---|
| `full-disk-resumed` and `full-disk-resumed-cosine` | `6f4e202` | The training is stopped after step 4 | It trains all 8 steps | **The harness.** NeuralSurgeon looks for a stop request at most every 0.25 seconds. For a full disk at this commit the harness makes a tick a millisecond, so that time never passes. These are the only two scenarios there with both |
| `resumed-again-ends-interrupt` | both | Ctrl-C after step 3 ends the training | It trains on | **The scenario cannot be done.** Ctrl-C comes within `scheduler.step()`, and this training has no scheduler. The simulator took it anyway, and the harness ignored it. Both should have refused |
| `two-writers-resumed-while-it-trains-cosine` | both | `n3` holds | `n3` has nothing to judge | **What the harness can see.** The program is killed right after it listed the snapshots. The simulator knows its choice then; the harness knows it only when a file is opened |

- **`n4` at `6f4e202`** was predicted to fail in `resumed-again-ends-interrupt`, and passes. That is the failure that was not seen.
- **`n2` fails in `full-disk-resumed-cosine` as predicted, but in a training that did not stop.** It is counted as seen, and says less than the others.
- **The harness counted these runs, and it should not have.** It looks whether each fault struck, but not whether a training ended the way its scenario says. In all other cases the order of the steps shows that it did.
- **The silent check was noticed because of [ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2026-12-29-a-silent-check).** By the older rule those 20 runs would have agreed.

## Is the rest too good?

- **The comparison objects when it should.** It did in 40 runs, and called 20 others silent.
- **It is not only the results that agree.** In 2,120 of the 2,220 runs the real program took the same steps at the same ticks as the simulator, from the first to the last ([`steps.txt`](data/exp-0104/steps.txt)). The campaign does not ask for that.
- **The other 100:** 40 are three of the scenarios above. In 60 one or two steps are a tick apart, with the same result: after findings that found no room, `afa2700` reads the run once more to print them, and the simulator does not (40); an error is reported a tick earlier (10); the known fourth place of EXP-0103, `tensors.json` before `meta.json` (10).
- **Some of the same scenarios fail before the repairs:** 31 of the 59 that ran at both. That speaks only for the check that failed. It is so for 37 of the 660 passes at `afa2700`. For the others these runs do not show that the check could have failed.
- **All ten runs of a scenario gave the same,** steps included. So this is evidence of 222 kinds, not of 2,220.

## What an agreement does not say

The review looked for this, partly with a NeuralSurgeon that it had damaged on purpose.

- **Not that each repair was tested.** With the later heartbeat of T17 taken out, 35 of 37 scenarios still agree; without the lock, 10 of 13. EXP-0105 names a scenario for each repair that does need it.
- **Not that the fault mattered.** In 21 of 157 scenarios the result is the same without it, and in 20 more only an exit status or a count differs.
- **Not that the detectors find anything.** `n5` asks when a run was analyzed. Only the outcome shows a finding, in the 22 scenarios with a bad step.
- **Not that missing steps are counted at `afa2700`,** except in one scenario of 112.
- **Not that recorded values are right.** Nobody looks at the numbers, the histograms or an adapter's parent.
- **Not that no two runs ever share a directory.** Two commands ask for one name in 20 of the 130 passes of `n6`.
- **One pass of `n2` is an exemption:** in `no-faults-resumed-three-times-cosine` three steps have another learning rate, and NeuralSurgeon warns that this can be.

## Limits

- **One order of steps for each scenario,** and the simulator was built from the code of these commits. Agreement is no proof.
- **104 scenarios ran only at `afa2700`,** where nothing was predicted to fail and nothing did.
- **A run that looks dead and then goes on is in four of them,** and T20 is in none.
- Not tried: power loss, a write cut in half, several workers, a GPU, macOS, one order of threads against another.
- **The causes in the table above were a first look,** from reading the source and the steps. The trials are in EXP-0105.

## Data

In `data/exp-0104/`: all 2,220 observations, the two comparisons (`results/`), what the harness printed (`runs-*.txt`), the counts ([`counts.txt`](data/exp-0104/counts.txt)), and the full record of one run for each scenario named here (`records/`). The other records, 0.6 GB with the run directories, are not kept; `records-*.sha256` has the digests of all of them, and the runs can be made again.

## AI assistance

Claude ran the campaign, compared the results and wrote this record. The student should be able to explain why the six cases stay discrepancies although their cause seems clear, why `incomplete` is the right status, and what the runs at the older commit are for.

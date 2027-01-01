---
title: "AI review of the predictions for IntelligenceOS's decisions, and the answers"
type: experiment
status: in-progress
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# AI review of the predictions for IntelligenceOS's decisions, and the answers

The reviewer was a separate AI agent that wrote neither the model nor the harness nor IntelligenceOS ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It is the one that reviewed [the harness](ai-review-intelligenceos-harness.md). It wrote a second model in another language, from IntelligenceOS's source alone, and ran about 1,500 scenarios of its own on the real program, none of them from the campaign. Its [report](data/ai-reviews-2027-01-01/intelligenceos-predictions.txt) is kept as it was written. [EXP-0117](EXP-0117-intelligenceos-control-predictions.md) describes the corrected predictions.

**Its verdict on the first version (Chronos `c328dfb`): do not fix these predictions.** It expected about 304 of the 1,201 not to come out. 232 would have ended otherwise, and about 72 would have been inconclusive in every run. **Most of this was the fault of the harness, some of the model, and none of IntelligenceOS.**

## Findings and answers

| | Finding | Answer |
|---|---|---|
| 1 | The stand-in always gives the later evaluation the better answers. 179 predictions are wrong for this alone | **Right.** The answers follow what the scenario says now. Two models that are each better cannot be had, and are refused |
| 2 | About 36 predictions at each commit are inconclusive in all ten runs: the witness does not understand an unreadable ledger while a command uses it | **Right.** Witness, checks and the library that makes the ledger fail are corrected |
| 3 | The model serves requests that wait for the control API in the wrong order. 23 predictions | **Right.** First come, first served |
| 4 | The model lets a command pass `check-inputs` with an unreadable ledger | **Right.** |
| 5 | NeuralSurgeon writes a record of its own, which the model did not know | **Right.** Modelled |
| 6 | The harness reports `w4` and `w6` as failed for a request to `auto` without a task, and the program did nothing wrong | **Right.** A false alarm in `w6`, the check that matters most. Corrected |
| 7 | Four smaller differences | **Right.** |
| 8 | `w9` cannot fail for a deployment or a request in any scenario | **Right.** Two spaces have evaluations that claim to be simulations |
| 9 | Without `max_age` evidence from the future counts, and `w6` holds | **Right, and it stays:** the program does so, and its documents disagree. It is a limit of the campaign, and a question to IntelligenceOS's owner |
| 10 | `w12` is nearly untested at `f9a021b`; `w4`, `w10` and `w11` fail nowhere | **Right.** It is said |
| 11 | 23 causes in the descriptions are wrong | **Right.** Corrected |
| 12 | 45 % of the faults change nothing | **Right.** It is counted and said: 494 of 1,255 now |
| 13 | 614 files are 577 different runs | **Right.** Runs are compared without the clock's moves |
| 14, 15 | How far "not tried before" and "every repair is needed" go | **Accepted.** The record says what the list knows |
| 16 | Three damages that nobody notices are missing scenarios | **Right.** Three spaces more, and two of the three are noticed now. The third at `209ae9f` only |

**No scenario was run on the real program to answer a finding.** 516 neighbours of the new scenarios were.

## The second look

Under way: the same agent looks at the corrected model, harness and predictions.

## Limits of this review

One Linux machine. The reviewer learned some of its findings from runs on the same harness, so there its model is no independent test; it says which. Author and reviewer are both language models and can miss the same thing.

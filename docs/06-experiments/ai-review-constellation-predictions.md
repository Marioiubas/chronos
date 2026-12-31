---
title: "AI review of the predictions for Constellation's executor, and the answers"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# AI review of the predictions for Constellation's executor, and the answers

The reviewer was a separate AI agent that wrote neither the model, the harness nor Constellation ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read the real source, wrote a second model of its own, and compared. **It ran no scenario of the campaign on the real program**, and neither did the author. [EXP-0110](EXP-0110-constellation-predictions.md) describes the corrected version.

**Its verdict, three times: no wrong prediction, and nothing that blocks the runs.** Its own model gives the outcome and the checks of all 474 predictions in 18,960 simulated runs, and all 178 recorded real cases.

The three reports are kept as written, except that the name of the language model was taken out of the first line: [first](data/ai-reviews-2026-12-31/constellation-predictions.txt), [second](data/ai-reviews-2026-12-31/constellation-predictions-second-look.txt), [third](data/ai-reviews-2026-12-31/constellation-predictions-third-look.txt).

## The first look, at `184793f`

| | Finding | Answer |
|---|---|---|
| 1 | About 40 descriptions name the wrong known fault: T1 where a failed `free` is the cause (T3), or T3 and T6 swapped | **Right.** The cause is asked for first now |
| 2 | "Not tried" says more than is known: hundreds of thousands of random schedules were not kept | **Right.** It says "not among the 2,677 that were kept" |
| 3 | Three paths of the repaired code are reached by no scenario | **Right.** 37 scenarios more. For one path the reviewer's proposal was not enough, and it agreed later: the run also needs exactly as many further faults as recoveries |
| 4 | A wrong number, 18 instead of 7, in one campaign file | **Right.** |
| 5 | Other changes that few or no scenarios show | **Partly added:** the third device's restore and two time-outs. The rest is in the limits |
| 6 | In three scenarios one fault changes nothing | **Written down.** |
| 7 | Four predicted failures can never be observed | **Named** in the campaign file and in EXP-0110 |
| 8 | A run on the real CPU device can be inconclusive by bad luck | **Written down.** |
| 9 | One question of the campaign format can never fail here | **Written down.** Another number does its work |
| 10 | A wrong text in two files, and a missing page | **Corrected.** |

## The second look, at `3207754`

| | Finding | Answer |
|---|---|---|
| 1 | `k6` says T3 in six scenarios where the cause is T6 | **Right.** Corrected |
| 2 | The table of damages counts what the model notices; the harness would notice up to ten fewer in three lines | **Said** in EXP-0110 |
| 3 | One path is still shown by nothing: a fault with no recovery left fails a run whose outputs are all there | **Six scenarios more.** Whether it is intended is the maintainer's question |
| 4 | Texts that a reader cannot understand | **Corrected.** |
| 5 | A fourth scenario in which one fault changes nothing | **Written down.** |

## The third look, at `47acde3`

Three remarks about texts. Two are answered on the page of EXP-0110, which did not exist yet. The third stays: nine descriptions give only the name of a group as their reason.

## Limits of this review

The reviewer could not check what the real program does, and it says so. None of the recorded real cases has an operation that no output needs, so for 15 scenarios it has only the source. Three small differences between its table of damages and the author's were not traced. Author and reviewer are both language models and can miss the same thing.

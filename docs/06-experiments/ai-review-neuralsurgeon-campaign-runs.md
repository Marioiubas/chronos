---
title: "AI review of the NeuralSurgeon campaign's runs, and the answers"
type: experiment
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# AI review of the NeuralSurgeon campaign's runs, and the answers

The reviewer was an AI agent that wrote neither the model nor the harness nor NeuralSurgeon ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the campaign files, the predictions and the raw runs, and read [EXP-0104](EXP-0104-neuralsurgeon-campaign-runs.md) last. [Its report](data/ai-reviews-2026-12-29/neuralsurgeon-runs.txt) is kept as it was given. No person has reviewed the runs.

**Its verdict: the runs support the comparison, with limits.** The numbers are right, no prediction changed after the runs began, and none of the six differences is a fault of NeuralSurgeon. But "agrees" often says less than it looks. The runs show that the real program ended as the model said. **They do not show that each repair was put to the test.**

| | Finding | Answer |
|---|---|---|
| 1 | `n5` does not test the detectors. With a NeuralSurgeon that never writes a finding it passed in 9 of 9 runs | **Right.** `n5` is about when a run was analyzed, not about what is found. Stated in EXP-0104 |
| 2 | Most scenarios about a repair still agree when that repair is taken out | **Right, and the heaviest.** [EXP-0105](EXP-0105-neuralsurgeon-campaign-triage.md#which-scenario-needs-which-repair) names, for each repair in the model, a scenario that fails without it. They are the harness's known ones, not the campaign's |
| 3 | In 21 of 157 scenarios the fault changes nothing in the result, and in 20 more only an exit status or a count | **Right.** Stated in EXP-0104 |
| 4 | At `afa2700` only 1 of the 112 passes of `n4` had missing steps to count | **Right,** counted again here. Stated |
| 5 | The harness checks the faults and not whether a training ended as its scenario says | **Right, and repaired** in the harness ([EXP-0105](EXP-0105-neuralsurgeon-campaign-triage.md#the-harness-repaired)). The models are published and stay |
| 6 | "A pass at `afa2700` is not blindness in the 59 scenarios that ran at both" is too much | **Right, corrected.** The same check had failed before in 37 of 660 passes, counted again here |
| 7 | One pass of `n2` rests on an exemption that the page does not name | **Right, now named** |
| 8 | The comparison is silent about missing measurements, and about checks that are `not_observable` | **Right. Nothing of the kind happened here.** The change concerns every campaign, so it is in the backlog for the owner's word |
| 9 | Nobody looks at the values that NeuralSurgeon records | **Right.** Stated |
| 10 | `n6` had two commands with one name in 20 of 130 passes, and `n1` sees only renames | **Right.** Stated |
| 11 | `steps.py` compares who took a step and when, not which step | **Right.** The reviewer compared that too, and it holds |
| 12 | "4 runs at a time" holds only until 08:34 | **Corrected** |

**What it checked itself:** the outcomes of 666 runs from the raw files, every digest and count, the causes of the six differences, and 465 runs of its own, among them 292 with a damaged NeuralSurgeon. Those are not evidence for the campaign.

**What it could not check:** the times come from this machine's clock only. It did not look at other orders of steps, at macOS or a GPU, or at whether the model follows from the source.

**EXP-0105 and the corrections were not reviewed again.** They change no prediction, run or verdict of the campaign.

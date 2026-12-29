---
title: "AI review of the NeuralSurgeon campaign's predictions, and the answers"
type: experiment
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# AI review of the NeuralSurgeon campaign's predictions, and the answers

The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read the predictions as they were first committed (Chronos `2b296eb`), the harness, and NeuralSurgeon's source at both commits. It ran no scenario of the campaign on the real program. Its [report](data/ai-reviews-2026-12-29/neuralsurgeon-predictions.txt) is kept as it was written. [EXP-0103](EXP-0103-neuralsurgeon-predictions.md) describes the corrected predictions.

**Its verdict: "Do not start N4 yet."** Ten of the 59 predictions at `6f4e202` did not follow from the source, 110 of the 1,180 runs could never have counted, and the comparison agreed with runs in which every check was silent. It found no wrong prediction at `afa2700`.

## Findings and answers

| | Finding | Answer |
|---|---|---|
| 1 | At `6f4e202` a training that starts on a full disk dies at its first heartbeat. Five predictions were wrong, and two texts said that no heartbeat is due | **Right.** The model of that commit has no heartbeat and stays as it was published. The rule now takes no such scenario for that commit. The texts are corrected |
| 2 | A kill after a write that found no room was always inconclusive | **Right, a fault of the harness.** It counts such a write as done now, and looks that its file is empty. The harness's own check asks this at three places. A kill after a removal that found nothing had the same fault |
| 3 | Two scenarios with a late error use the model of `6f4e202` where it is known to be wrong | **Right.** The rule excludes them |
| 4 | In three scenarios two programs write into one open file. The real file is then a mixture, and the model calls it whole | **Right.** The rule excludes them |
| 5 | A run in which a check is silent, or missing, or in which no fault was made, agreed | **Right, the most important one.** In `chronos-campaign/2` such a run is a gap now, and the campaign is not complete ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2026-12-29-a-silent-check)). 106 real runs of EXP-0100 show no gap, and a changed copy of them shows each one |
| 6 | No fault is aimed at the repaired code of `afa2700` | **Right.** 104 scenarios more, for that commit alone, aim a fault at each of its steps |
| 7 | The groups cover less than their descriptions say | **Right.** The new choice covers more, and [EXP-0103](EXP-0103-neuralsurgeon-predictions.md#what-the-59-do-not-cover) says what is missing. A scenario that asks no check is not taken any more |
| 8 | "Known" was decided by conditions, not by cause, and "one kind is new" said too much | **Right.** Each scenario now says that it names trials *under one of its conditions*. The damaged `findings.json` has T4's cause, in another file |
| 9 | Four small errors in the records | **Right.** Corrected |

Findings 1, 3 and 4 are places where the published model of `6f4e202` differs from the program. They are kinds 1 of [ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) §7, model errors, found before any run. No prediction was widened: the scenarios were left out by a rule, and others were drawn in their place.

## The second look

The same reviewer looked at the corrected version, Chronos `f50420f` with the harness at `ba7369e` ([report](data/ai-reviews-2026-12-29/neuralsurgeon-predictions-second-look.txt)). **Its verdict: "The runs may start."** It found no wrong prediction at either commit and no scenario that can never count. It made all 222 predictions again, and `witness.py` accepted all 348 strikes in evidence made from the model's traces.

| | Finding | Answer |
|---|---|---|
| 1 | In 12 of the 19 pauses nothing happens that the pause is there for: no other program works on the paused run | **Right.** Corrected before any run: the rule now asks for such a program, and a test fails if one is missing. 14 of the 19 scenarios were replaced |
| 2 | A check that is `not_observable` in every run still agrees | **Right, and on purpose.** This harness says it only for runs that do not count. N4's record is to say how often each check was judged |
| 3 | A fourth place where the model of `6f4e202` is wrong is known and was not named | **Right.** Named now. No prediction depends on it |
| 4 | Six statements were false or too strong | **Right for five.** Corrected. The 106 runs are in the repository: they are EXP-0100's, and a test reads them. The text did not say so, and does now |

## The third look

The same reviewer looked at the 14 new pauses ([report](data/ai-reviews-2026-12-29/neuralsurgeon-predictions-third-look.txt)). **Its verdict: "The runs may start."** It worked out all 14 from the source and found no wrong prediction. It also found that it had been wrong about the 106 runs.

| | Finding | Answer |
|---|---|---|
| 1 | In no new pause of a training is the silent run taken for dead: the analysis asks at 15 ticks or before | **Right.** The text said more. [EXP-0103](EXP-0103-neuralsurgeon-predictions.md#limits) names the four scenarios that do test it. No scenario was added |
| 2 | In the pause before `claim-dir` nobody claims the name meanwhile | **Right.** The text is corrected, and the scenario stays |
| 3 | A placeholder in this page | It is this section |

## AI assistance

An AI agent made the review, and Claude Code, which wrote the predictions, wrote the answers. No person has reviewed this.

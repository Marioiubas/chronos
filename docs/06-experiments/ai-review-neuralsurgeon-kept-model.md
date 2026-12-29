---
title: "AI review of the model of NeuralSurgeon after T17 to T19, and the answers"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# AI review of the model of NeuralSurgeon after T17 to T19, and the answers

The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read the model before its first commit and NeuralSurgeon's source at `afa2700`, ran the real program, and changed a copy of the model. Its [report](data/ai-reviews-2026-12-28/neuralsurgeon-kept-model.txt) is kept as it was written. What it reviewed was never published; [EXP-0102](EXP-0102-neuralsurgeon-kept-model.md) describes the corrected model.

**Its verdict: the new version does what the source does, the three older versions did not change, and "the checks are weaker than the program".**

## Findings and answers

| | Finding | Answer |
|---|---|---|
| 1 | `n5` excused T17 itself: a heartbeat that is taken away too early counted like one that grew old | **Right.** Only the age of the last heartbeat counts now. With T17 put back, `n5` fails |
| 2 | `n2` failed although the README names what happened: a resume read the state file just as it was put in place. 11 of 1.6 million draws | **Right, a false alarm.** The lost call is noted when the state file is read. All 11 draws pass |
| 3 | `n5` excused an analysis for good, also if the run then trained on. The real program does this, and `FORMAT.md` does not name it | **Right: T20.** The excuse ended with the run's next step (corrected again, see below). `t20-run-goes-on` shows it |
| 4 | The comment on `analyze` said too much: the command analyzes once more | **Right.** The model now makes the command's two extra looks and its second analysis |
| 5 | After a late error the real files have a row more too | **Right.** A line in the limitations |
| 6 | Heartbeats came before a snapshot and with each periodic `meta.json`. In the source they come after it, and at most once a second | **Right.** They come after a step's files now. The limit of one a second is named as a limitation |
| 7 | Eight texts were wrong or out of date | **Right.** Corrected |

Of its 39 planted errors, eight were noticed by no test. New tests notice the two that it called real gaps, a heartbeat that finds no room, and a fault at that step.

## The second look

The same reviewer looked at the corrected version ([report](data/ai-reviews-2026-12-28/neuralsurgeon-kept-model-second-look.txt)). It is still an agent that wrote neither side. It found findings 1, 2 and 5 corrected, 6 but for one case, and 3, 4 and 7 in part. "Most of the newly modeled behaviour is tested by nothing."

| | Finding | Answer |
|---|---|---|
| 1 | `n5` drew its line at a further step, and `FORMAT.md` speaks of the heartbeat. So it excused a run that stood still in its last step and had a heartbeat again, and it failed for a run that did steps on a full disk and could not say so | **Right, both.** The excuse ended when the run had a heartbeat before its end began (corrected once more, see [the review of the harness](ai-review-neuralsurgeon-harness.md#the-harness-for-afa2700)). The three `n5-slow-run-*` scenarios were of the wrong kind: they stand still in the end of the run now |
| 2 | Two texts said that the command's second analysis is not modelled | **Right.** Corrected before the report came |
| 3 | [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md) said that no scenario fails at the newest commit | **Right.** It names T20 now |
| 4 | When a run is asked to stop, its heartbeat comes before the snapshot of that stop, and not after it | **Right.** Corrected, and tested in both orders |
| 5 | Two full disks can never be in one generated schedule, and nothing says so | **Right.** The event's text says so, and a test asks it |
| 6 | A test looked at any analysis and not at the one that saved; a disk that waits for `open-meta` stays full; a rare order in which `meta.json` is left out wrongly | **The first two are corrected.** The third stays: it needs a pause right before that file and room that comes back within it |

Of its 24 new planted errors, 16 were noticed by no test. New tests, three of them from its own scenarios, notice all but the one that it called harmless. Altogether 36 of 37 are noticed now.

## Limits of this review

One Linux container. The registry and the adapters did not change and were not looked at again. The harness's change is reviewed apart. Author and reviewer are both language models and can miss the same thing.

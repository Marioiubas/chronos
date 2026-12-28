---
title: "AI review of the model of NeuralSurgeon's repaired main, and the answers"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# AI review of the model of NeuralSurgeon's repaired main, and the answers

The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read the model at `bef59c3` and NeuralSurgeon's source at `1c74c4f`, ran the real program, and changed a copy of the model. Its [report](data/ai-reviews-2026-12-28/neuralsurgeon-settled-model.txt) is kept as it was written.

**Its verdict: "What the third version models is mostly right", and "It is not complete".** The real program resumes wrongly without a word in ways that the model could not show. The corrected model is the published one. The versions that were reviewed are earlier commits on the same branch.

## Findings and answers

"Checked" is what the author ran afterwards.

| | Finding | Checked | Answer |
|---|---|---|---|
| 1 | A resume can be wrong in silence: after `break`, after an error that follows another forward pass, and after Ctrl-C within `scheduler.step()` | All three on the real program, 108 trainings | **Right: T18.** The model has the three ends now. The README names `break`, so that is not a broken promise |
| 2 | `n5` did not judge runs that ended in an error, nor findings that are not empty | Read again in `FORMAT.md` | **Right.** It judges both |
| 3 | After the warning, `n2` looked at nothing any more | Read | **Right.** Only the learning rate is excused, and only by the missing call |
| 4 | Ten errors in the heartbeat's rules and beside them pass the tests | All ten tried again | **Right.** New tests; see [EXP-0099](EXP-0099-neuralsurgeon-settled-model.md#can-the-tests-see-a-wrong-model) |
| 5 | Without room for `tensors.json` the findings of others stay | Read in the source | **Right.** The model writes that file now |
| 6 | `max_steps` counts from the first step of the whole training, and an error run without room exits with 1 | Read in the source | **Right.** Both corrected |
| 7 | `neuralsurgeon analyze` can say "no problems found" about a part of a run | On the real program, three cases | **Right: T19.** The command line is not modelled; it is in the [sixth request](neuralsurgeon-sixth-request.md) |
| 8 | Some comments and limitations said too much or too little | Read | **Right.** Corrected |

## The second look

The same agent then looked at the corrections, at commit `7e19a72` ([report](data/ai-reviews-2026-12-28/neuralsurgeon-settled-model-second-look.txt)). **The rules match the source except for one detail, and the two checks were still silent in five cases where a promise is broken.** It found no case in which they fail wrongly. All five were read again in the documents, and they are right.

| | Finding | Answer |
|---|---|---|
| 1 | After a late error of three steps or more, the README promises the missing step, and the program only warns | `n2` fails there now. Added to T18 as a question of the README |
| 2 | The warning excused any learning rate | It excuses a rate that is behind by the missing calls, and no other |
| 3 | A missing step that is made and not said passed | `n2` fails |
| 4 | Findings of a part next to lost steps passed, although nothing said that steps were lost | `n5` fails |
| 5 | A `break` could excuse older snapshots without a test noticing | A test |
| 6 | After a late error the real `meta.json` counts one step more | Not modelled; a line in the limitations |
| 7 | `max_steps` counts from the first step at the two older commits too, and their models do not do so | **Right, and it stays:** those models are published. A comment in the source and a line in [EXP-0099](EXP-0099-neuralsurgeon-settled-model.md#limits). It matters only if `max_steps` is smaller than the step a training is resumed at |
| 8 | Two comments and the list of notes for `n2` said too little | Corrected |

The answers to this second look were tested with the errors that it named, and were not reviewed a third time.

## Limits of this review

One Linux container. IntelligenceOS's reader, the registry, real `SIGKILL`s, a disk that is really full and several optimizers were not checked. Author and reviewer are both language models and can miss the same thing.

---
title: "AI review of the model of NeuralSurgeon's run record, and the answers"
type: experiment
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# AI review of the model of NeuralSurgeon's run record, and the answers

The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read the models at `b794a55` and NeuralSurgeon's source at both commits, ran the real program, and changed a copy of the models. Its [report](data/ai-reviews-2026-12-27/neuralsurgeon-model.txt) is kept as it was written.

**Its verdict: the rules that are modelled match the source, but the real `de4f368` breaks two checks in schedules the models could not express.** So the sentence "no check fails at `de4f368`" was true only of what was modelled. The author had already written it into the drafts of the records, and it is corrected there.

## Findings and answers

"Checked" is what the author ran afterwards.

| | Finding | Checked | Answer |
|---|---|---|---|
| 1 | A run ended by `stop`, `max_steps` or an interrupt resumes with the wrong learning rate | On the real program with a test of the author's own: 16, 16 and 13 of 16, at both commits | **Right: T13,** a defect to report. The models now have early ends |
| 2 | After an analysis of a live run, a bad run can keep "no problems found" | With the reviewer's script and a test of the author's own | **Right: T14,** a question to NeuralSurgeon. The models now have `analyze` |
| 3 | The digest of an adapter is computed before the copy and not compared | Not run | **Right.** A line in the models' limitations |
| 4 | `n5` says more than the documents promise | Read again in `FORMAT.md` | **Right.** It is a question now, for both commits |
| 5 | `n1` is too wide as a promise: the documents do not name the registry's files | Read in the source | **Kept.** The function that writes them says in its own text that readers "only ever see complete files", at both commits. Right for `meta.json` at `6f4e202`, which `FORMAT.md` does not name |
| 6 | `n3` counts as tried when no file was missing | Counted again: 83 of 20,000 schedules instead of nearly all with a scheduler | **Right.** It counts only the cases that matter now |
| 7 | Nine of 29 errors put into the models pass the tests | All nine tried again | **Right.** New tests; see [EXP-0096](EXP-0096-neuralsurgeon-run-record-model.md#can-the-tests-see-a-wrong-model) |
| 8 | The readers of campaigns and of the corpus still ask for commits of 40 digits | Read | **Right.** Left for N3, and written into ADR-0073 |

## Limits of this review

One Linux container. The kills and full disks of finding 2 were placed by replacing functions in the test process. The corrections were not reviewed again. Author and reviewer are both language models and can miss the same thing.

---
title: "2026-12-27 — A model of NeuralSurgeon's run record"
type: journal
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# 2026-12-27 — A model of NeuralSurgeon's run record

## Done

- The owner merged NeuralSurgeon's pull request 12. Its `main` has the same files as the commit that was tested.
- N1 of [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md): two models, eight checks and 32 scenarios ([EXP-0096](../06-experiments/EXP-0096-neuralsurgeon-run-record-model.md)). The older model gives what the trials showed.
- An [AI review](../06-experiments/ai-review-neuralsurgeon-model.md) found two failures of the merged commit that the models could not express, T13 and T14. Both were repeated on the real program, the models were extended, and a [fourth request](../06-experiments/neuralsurgeon-fourth-request.md) was written.

## Learned

- **A model finds what a trial does not look for.** All trials of the registry asked for versions and exit codes. The model asked whether the files are there, and they were not. The real program did the same, five times out of five.
- **A fault that no longer strikes is a result.** After the repair the second process never comes to the step at which it was to be killed. A test must say that, or it passes for the wrong reason.
- **One small assumption was in a shared format:** that a commit has 40 digits.

- **"No check fails" says as much about the model as about the program.** A million schedules found nothing, because no schedule could end a training early. The first draft of these records said that nothing was to be repaired. That was wrong, and only a reader who had not built the model saw it.
- **A test that passes may not look.** Nine of the reviewer's 29 changes to the model went unnoticed.

## Next

NeuralSurgeon repairs T13 and answers T14. Then N2, a harness that does this to the real program, on the owner's word.

## AI assistance

Claude Code wrote the models, the tests and the records.

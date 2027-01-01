---
title: "2027-01-01 — The IntelligenceOS campaign is finished"
type: journal
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# 2027-01-01 — The IntelligenceOS campaign is finished

## Done

- W5 of [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) ([EXP-0119](../06-experiments/EXP-0119-intelligenceos-campaign-triage.md)).
- An AI agent that wrote neither side [reviewed the runs](../06-experiments/ai-review-intelligenceos-runs.md). EXP-0118 is corrected after it.
- The model has a fourth revision. It predicted 36 new schedules, and 720 runs of the real program agree.
- The harness no longer holds a request for an older, unrelated answer.
- Eleven examples are in the regression corpus, which has 36 entries now.
- A [report](../06-experiments/intelligenceos-campaign-report.md) for IntelligenceOS's maintainer is ready.

## Learned

- **The first explanation that fits is not yet the right one.** A rule in the harness explained the miss well. The reviewer switched it off, and nothing changed.
- **An exception in a check must say what it hides.** I left NeuralSurgeon's records out of `w11` for a good reason. Behind that exception was a gap that the campaign had met five times.
- **"Nothing to judge" is no pass.** The corpus refused an example in which the repaired program simply does nothing. Better examples were needed, and not a milder rule.
- **A model corrected to fit the data must be tried on new data.** That it then fits all 1,204 old pairs was to be expected.

## Next

The owner pastes the report. With W5 the five campaigns of Phase 3 are finished.

## AI assistance

Claude Code did the triage and wrote this record. Another AI agent wrote the review. The owner decided to start W5.

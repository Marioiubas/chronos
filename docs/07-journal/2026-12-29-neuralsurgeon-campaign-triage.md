---
title: "2026-12-29 — What came of the NeuralSurgeon campaign"
type: journal
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# 2026-12-29 — What came of the NeuralSurgeon campaign

## Done

- N5 of ADR-0073 ([EXP-0105](../06-experiments/EXP-0105-neuralsurgeon-campaign-triage.md)). The campaign is finished.
- 100 trial runs confirm the causes of the six differences: four are errors of the harness, two of the simulator.
- An independent [AI review](../06-experiments/ai-review-neuralsurgeon-campaign-runs.md) of the runs. One sentence of EXP-0104 was too strong and is corrected.
- Seven small failures in the corpus, `NS-1` to `NS-7`, with 160 runs of the real program behind the small scenarios.
- The harness in NeuralSurgeon's draft pull request 16 is repaired.
- A [report](../06-experiments/neuralsurgeon-campaign-report.md) for the owner to paste.

## Learned

- **Take the repair out and see who notices.** The reviewer did, and most scenarios did not. Agreement with a model says that the model is right about these runs, and little about what they test.
- **A small case is a new test.** Making failures smaller moved two programs closer together, and the harness missed something it had never been asked.
- **Smaller is not always better for an entry.** Two small failures break a second check or leave nothing to judge after the repair.
- **What was never promised can still be a defect.** The older documents were silent about three of the seven, and the maintainer repaired them all the same.

## Next

Each on the owner's word: a campaign plan for Constellation, or the gap in the comparison that the review found.

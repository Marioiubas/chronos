---
title: "2026-12-26 — Predictions before any run"
type: journal
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# 2026-12-26 — Predictions before any run

## Done

- S3 of ADR-0070: Chronos places the harness's faults itself, and searched ten spaces. A rule chose 46 scenarios, and 132 predictions and three campaign files are committed ([EXP-0089](../06-experiments/EXP-0089-sandbox-predictions.md)). Nothing has run on the real program.
- Two [AI reviews](../06-experiments/ai-review-sandbox-predictions.md) by a separate agent. The first set was withdrawn after the first one.
- One line in Sandbox's harness, so that a campaign can read which program was tested.

## Learned

- **Review predictions before the runs, not after.** Eight scenarios could not have given a fair result. Afterwards, taking them out would have looked like hiding something.
- **A model can do what a test tool cannot.** The model kills after a step that was refused. The harness never does.
- **"It fits my reading of the rules" is no test.** The reviewer used the harness's own code instead, and found what the reading had missed.
- **A test that uses the same function as the thing it tests agrees with itself.** The list of new failures is now written by hand.
- **Known has to mean seen.** Two failures were called known because their cause was. Nobody had seen them.

## Next

S4 on the owner's word: ten runs for each scenario, on GitHub.

## AI assistance

Claude did this work and wrote this entry. The reviews were made by an AI agent too. No person has reviewed it.

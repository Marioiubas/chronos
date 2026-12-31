---
title: "2026-12-31 — 9,890 runs of Constellation's executor"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — 9,890 runs of Constellation's executor

## Done

- K4 of [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md): every schedule ran ten times on the real executor, in up to three ways, and all runs are as predicted ([EXP-0111](../06-experiments/EXP-0111-constellation-campaign-runs.md)).
- Because that looked too good, three controls: every device call compared with the model's, the runs compared with the wrong predictions, and 25 damaged copies of the real executor.
- Two tests repeat the comparisons from the files that are kept. No scenario, prediction or campaign file changed, and the Java part did not change.

## Learned

- **Agreement needs controls of its own.** "No discrepancy" is also what a broken comparison says.
- **A damaged model foretold much of what a damaged program does, not all.** Of 22 kinds of damage made in both, 14 gave the same number, three nearly, and five another one.
- **The first control looked right and was not.** A damage in a second place, where nothing is left to do, changed nothing. Only the damage in the first place was the one that had been meant.
- **My first explanation of "not observable" was wrong for seven schedules.** Counting them showed it.

## Next

The owner decides about K5: a review by an agent that wrote neither side, small examples for the corpus, and a report to the maintainer.

## AI assistance

Claude Code ran the campaign, made the controls and wrote this record. The owner decided to start it.

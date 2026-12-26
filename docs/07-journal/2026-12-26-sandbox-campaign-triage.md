---
title: "2026-12-26 — A check that was never at risk"
type: journal
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# 2026-12-26 — A check that was never at risk

## Done

- S5 of ADR-0070, the last step for Sandbox ([EXP-0091](../06-experiments/EXP-0091-sandbox-campaign-triage.md)): an AI review by an agent that wrote neither side, three corpus entries, and a [report](../06-experiments/sandbox-authority-report.md).

## Learned

- **Ask of every pass whether it could have failed.** `b25` agreed 270 times, and no run had created the situation it is about. Counting agreements hides that.
- **Try the predictions on the wrong version.** Those for one repaired version fit the other in 39 of 46 scenarios. That says more about what a campaign can tell apart than its own total does.
- **A dead daemon does nothing wrong.** A kill right after the step makes some checks pass for free.
- **Stop when a step fails.** The predictions of the last scenario were not written, and the runs started all the same. They were thrown out as evidence and made again.

## Next

The owner's choice: a test for Sandbox, a model of its newest `main`, or the next campaign.

## AI assistance

Claude did this work and wrote this entry. Another AI agent reviewed the campaign. No person has reviewed either.

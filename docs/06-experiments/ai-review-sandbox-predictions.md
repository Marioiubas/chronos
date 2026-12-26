---
title: "AI reviews of the Sandbox predictions, and the answers"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# AI reviews of the Sandbox predictions, and the answers

The reviewer was an AI agent that wrote neither the scenarios nor the harness nor Sandbox ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It reviewed S3 of ADR-0070 ([EXP-0089](EXP-0089-sandbox-predictions.md)) twice, before any of the scenarios ran on the real program. Both reports are kept as they were written; paths in them point to a scratch directory. **No person has reviewed this.**

| | Chronos | Verdict | Report |
|---|---|---|---|
| First review | `9205c2e` | "Do not run yet" | [report](data/ai-reviews-2026-12-26/sandbox-predictions.txt) |
| Second look, by the same agent | `8b7cd21` | No scenario to withdraw, two texts to correct | [report](data/ai-reviews-2026-12-26/sandbox-predictions-second.txt) |

It did not run the real program. It turned the model's traces into what the harness would have recorded, and gave them to the harness's own checks.

## First review

| | Finding | Answer |
|---|---|---|
| 1 | Three kills "after" a step that was refused never strike | **Right.** Withdrawn. The rule asks whether the step was done |
| 2 | Four scenarios revoke a capability that was never given out | **Right.** Withdrawn. The harness is unchanged, so its revision stays |
| 3 | A command at the tick of a kill is a race | **Right.** Withdrawn. Nothing else may happen at that tick, and the rule now also tries every fault alone 4 ticks earlier |
| 4 | An extended lease that no run can show | **Right.** Withdrawn. The attempt has to outlive its old lease |
| 5 | `b22` was never seen on the real program | **Right.** It is called new |
| 6 | Only GitHub's builds have the pinned digests | **Right,** and now said in the campaign files. S4's runs have to be GitHub's |
| | The tests do not show that a fault strikes in the harness | **Partly answered.** The withdrawn scenarios are now a test of the rule. Whether a fault strikes is known only when it runs |

## Second look

| | Finding | Answer |
|---|---|---|
| 1 | The limitation about `b4` was wrong | **Corrected** in the campaign files and the record |
| 2 | `b2` for a capability is new too | **Corrected** in two descriptions |
| 3 | The rule on renewals had a gap, which no scenario hits | **Closed,** with a test |
| | One function writes what was known and also checks it | **Answered.** The test has a list of the new failures, written by hand from the records |
| | Three scenarios may race at the end of a failed revocation | **Named as a limitation** before any run |

**These last corrections were not reviewed again.** They change no command, time, fault or prediction.

---
title: "AI review of the fourth Sandbox model, and the answers"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# AI review of the fourth Sandbox model, and the answers

The reviewer was a new AI agent that wrote neither the model nor Sandbox ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read and ran Chronos `d380f7a` and Sandbox `169912a`. Its
[report](data/ai-reviews-2026-12-26/sandbox-row-on-model.txt) is kept as it was written; paths in it point to a scratch directory. No person has reviewed this.

**Its verdict: stands with corrections.** The order of steps follows the source. It found no fault in Sandbox that Sandbox does not name itself. All findings were right but for one sentence. The corrections are in `579be16`.

| | Finding | Answer |
|---|---|---|
| 1 | Between the last question and the launch something can come, and the model has no such moment | **Right, now stated** as a limit, and `b24`'s title says less. The report says that the command was never seen to run. **In 2 of the author's 7 repeats it had begun** ([EXP-0087](EXP-0087-sandbox-row-on-model.md#the-moment-before-the-launch)) |
| 2 | `b18`, `b20` and `b24` miss a revocation that was on record before the attempt's first row | **Right, corrected.** `b16` had the same hole |
| 3 | `b25` excuses delays where nobody has the gate, and counts two at once twice | **Right, corrected.** Every step is tested |
| 4 | `b25` never judges a revocation that is answered without a row | **Right, corrected,** with a control |
| 5 | The model wakes the thread at the row, and the source only after the file | **Right, corrected.** Until then the usual look has to do, as in the source |
| 6 | `b25`'s bound is loose | **Right.** 12 steps instead of 30 |
| 7 | A slow reading of a file is not among the limits | **Right, added** |
| 8 | A revocation that ran out before the first row is passed over | **Right, added** to the limits. The trace does not say which came first |

**The proof that the corrections matter:** three of the reviewer's changes to the model broke a promise, and 60,000 to 120,000 drawn schedules did not notice. They are noticed now after 139, 361 and 1,348. Without a change, 300,000 stay clean.

## Limits of this review

One Linux container, debug builds, no macOS. The corrected model was not reviewed again. Author and reviewer are both language models and can miss the same thing.

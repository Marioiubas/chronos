---
title: "AI review of the Sandbox campaign's runs, and the answers"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# AI review of the Sandbox campaign's runs, and the answers

The reviewer was an AI agent that wrote neither the model nor the harness nor Sandbox, and had not taken part in the earlier reviews ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the campaign files, the predictions and the raw logs, and read [EXP-0090](EXP-0090-sandbox-campaign-runs.md) last. [Its report](data/ai-reviews-2026-12-26/sandbox-campaign-runs.txt) is kept as it was given.

**Its verdict: "the campaign holds". No wrong observation, and no fault of Sandbox that nobody had noticed.** It also says that the agreement proves less than the record claimed.

| | Finding | Answer |
|---|---|---|
| 1 | `b24` and `b25` agree without ever having been at risk | **Right.** `b25` has been tested since ([EXP-0091](EXP-0091-sandbox-campaign-triage.md)). `b24` stays a limit |
| 2 | Some checks pass because the daemon was killed, not because it did right | **Right, now stated.** For `b22` there is now a second scenario in which the daemon lives |
| 3 | The scenarios hardly tell the two later commits apart, and ten repeats are not ten pieces of evidence | **Right, now stated** |
| 4 | The totals count much that can hardly differ | **Right, now stated.** The verdicts stay as they are |
| 5 | `b8` is not what confirms its repair | **Right, now stated** |
| 6 | Where a renewal is not on record, `b6` relies on an inference | **Right, and a limit.** An attempt that outlives its lease is then counted under `b3`, `b4` or `b7`. No violation is lost, only its name may be wrong |
| | One wrong number and two overstatements in EXP-0090 | **Corrected** |

**What it checked itself:** all 1,320 outcomes from the raw logs without the harness's code, all 1,800 faults, the order of prediction and run by GitHub's own times, all digests, and 42 local runs of 14 cases. All agree.

**What it could not check:** the answers to revocations and renewals are kept only in the harness's record, and the digest of the daemon is what the workflow said.

**The corrections and EXP-0091 were not reviewed again.** They change no prediction, run or verdict of the campaign.

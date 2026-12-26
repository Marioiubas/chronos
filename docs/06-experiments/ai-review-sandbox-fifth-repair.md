---
title: "AI review of Sandbox's repair of T19 to T21, and the answers"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# AI review of Sandbox's repair of T19 to T21, and the answers

The reviewer was a new AI agent that wrote neither Sandbox, nor the repair, nor the model ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the code before and after, the programs and the request, and not the author's
results. Its [report](data/ai-reviews-2026-12-26/sandbox-fifth-repair.txt) is kept as it was written. No person has reviewed this. Public since 2026-12-26, like [EXP-0086](EXP-0086-sandbox-fifth-repair-linux.md).

**Its verdict: the change may be published as it is, from the side of the code.** It saw T19, T20, T21 and two of the small points fail before and hold after, on the real programs. Under a load of revocations, delegations, failing writes and kills it
found no lost entry, no deadlock and no daemon that stays.

| | Finding, all small | Checked by the author | Answer |
|---|---|---|---|
| 1 | The second announcement of a revocation, after its file, is not needed, and causes a limit of milliseconds that ADR-088 names | Read | **Right in the main.** It also covers finding 3 if that order is ever changed. Left to Sandbox |
| 2 | Every start of `broker exec` waits for a slow fence file, not only one with a fence | Read: the lock is taken before the fence is looked at | **Right.** Older than the repair. The sentence in ADR-088 is to be corrected |
| 3 | No test notices if an entry is put into memory after the gate is released | Seen, the same break | **Right.** The code is right; a test is asked for if it is cheap |
| 4 | The Build Log says "local only", and tells of a mishap | Read | **Right.** The first is corrected when it is published; the owner decides about the second |

It had not run the whole suite, clippy or the tests of `m17_ending` and `m17_over`. The author did (EXP-0086).

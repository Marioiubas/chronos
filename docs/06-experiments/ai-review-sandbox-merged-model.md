---
title: "AI review of the third Sandbox model, and the answers"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# AI review of the third Sandbox model, and the answers

The reviewer was a new AI agent that wrote neither the model nor Sandbox ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read Chronos `277d6d6` and Sandbox `a207ee2` and ran both. Its
[report](data/ai-reviews-2026-12-25/sandbox-merged-model.txt) is kept as it was written; paths in it point to a scratch directory that is gone. No person has reviewed this.

**Its verdict: stands with corrections.** The model assumed an order of steps in two places that the source does not have, and each hid a fault of the real program. All findings were right. The corrections are in `ebac628`.

## Two faults of Sandbox

| | Checked by the author | Answer |
|---|---|---|
| S1, a revocation waits for its file | Repeated with 4 s: agent +3.96 s, server +4.00 s. Busy disk without a tool, three runs: no delay | **Right.** Now T20 |
| S2, a refused attempt's MCP server works on | Repeated once: +17.97 s | **Right.** Now T19. The author had told the owner that this never happens |

## Findings about the model

| | Finding | Answer |
|---|---|---|
| 1 | A revocation is announced after its file, not after its row | **Right, corrected** |
| 2 | "A server never works for an attempt without its ready row" is false | **Right, corrected.** The limitation, the scenario and the test's comment are gone |
| 3 | Four violations pass the checks | **Right, corrected.** Each has its own trace in the tests |
| 4 | Starting a server takes seconds, and is one step in the model | **Right, corrected:** look, prepare, start. Two new scenarios |
| 5 | The search leaves out things | **Right, mostly corrected.** Policy versions, two capabilities, lost answers, a log that stays down, long delays and a caller that dies at any step are drawn. `b4` and `b11` count, `b11` where the scheduler can keep its rule. Waiting for the workload until it is refused has a scenario. Not drawn: a scheduler that counts what it only asked for. `b10` does not count, because T5 breaks it by the owner's decision |
| 6 | The macOS excuse covers too much | **Right, corrected.** It covers only attempts that ran when their own daemon was killed |
| 7 | An approval asked for early is dropped, and that hides a wrong row | **Right, corrected.** The author then showed it on the real program, once, with a debugger: **T21** |
| 8a | After reading the program only lease and scope are asked again | **Right, corrected:** a step of its own |
| 8b | What happened before the `session.start` row is not seen by the checks | **Right, corrected** for fences and revoked capabilities |
| 8c | The lease is given back after the last write to the caller, not at the answer | **Right, left.** Both are one step here |
| 8d | What a dead daemon leaves is not reported | **Right, now stated** as a limitation |
| | Missing limitations | **Right, added** |

## What the corrected model then found

T20 can also stop an attempt that was requested after the revocation ran out. The model showed it first, then the real program, twice ([EXP-0085](EXP-0085-sandbox-merged-model.md)).

## Limits of this review

One Linux container, debug builds, no macOS. The corrected model was not reviewed again. Author and reviewer are both language models and can miss the same thing.

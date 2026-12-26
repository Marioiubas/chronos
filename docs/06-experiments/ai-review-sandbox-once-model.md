---
title: "AI review of the fifth Sandbox model, and the answers"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# AI review of the fifth Sandbox model, and the answers

The reviewer was a new AI agent that wrote neither the model nor Sandbox ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read Sandbox `5cf2305` and read and ran Chronos `4e7512f`. Its
[report](data/ai-reviews-2026-12-26/sandbox-once-model.txt) is kept as it was written; paths in it point to a scratch directory. No person has reviewed this.

**Its verdict: the model is faithful for the change it covers,** and the four older ones are unchanged. The corrections are in `10b8984`.

| | Finding | Answer |
|---|---|---|
| 1 | Row and telling are one step in the model, and two in the source | **Right, corrected.** `tell-revoked` is a step now, and the real program was tried there, 5 times on each commit. ADR-088 was read again: it names nearly all of that window, and what is left fails to the safe side ([EXP-0092](EXP-0092-sandbox-once-model.md#a-window-that-is-left)) |
| 2 | Nothing notices if admission stops asking for revocations | **Right, corrected.** `b26` has a second half for it, a test looks for the admission itself, and there is a scenario with a fence |
| 3 | `b26` passes too easily | **Partly corrected:** a refusal for what had run out is seen now. That it misses the MCP server and an end recorded as stopped is among the limits. **One part is wrong:** a revocation that had itself run out is no excuse for the check |
| 4 | Wrong rates, and comments out of date | **Right, corrected.** The rates are gone, because they were first finds and no rates |

**The step of finding 1 changed the checks too.** With it, `b18`, `b20`, `b22` and `b24` judged an attempt from the row on, before the daemon could know. They judge from the telling on now, for this model only, and `b25` sees to it that the telling comes at once.

**The proof that the corrections matter:** the reviewer took the look at admission away, and 60,000 drawn schedules did not notice. Now it takes 3.

Not taken up: a test for the last instant of a revocation's term (`<` against `<=`), and two looks that can be left out without a check failing.

## Limits of this review

The reviewer ran no code of Sandbox. The corrected model was not reviewed again. Author and reviewer are both language models and can miss the same thing.

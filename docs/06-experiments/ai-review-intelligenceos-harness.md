---
title: "AI review of the harness for IntelligenceOS's decisions, and the answers"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# AI review of the harness for IntelligenceOS's decisions, and the answers

The reviewer was a separate AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It did not write the posture groups either, which matters for `w6` and `w9`. It got the harness before anything was published, and both programs. It wrote its own scenarios and its own damaged copies. Its [report](data/ai-reviews-2027-01-01/intelligenceos-harness.txt) is kept as it was written. [EXP-0115](EXP-0115-intelligenceos-control-harness.md) describes the corrected harness.

**What held:** 45 scenarios at both commits as known, also under load; all 68 copies of that version as listed; and 2,206 wrong places in scenarios of its own, all noticed.

## Findings and answers

| | Finding | Answer |
|---|---|---|
| 1 | Serious. Nothing noticed a gateway that uses an evaluation of other weights | **Right.** Two scenarios and two copies |
| 2 | Serious. A simulation that fails could not be said, so half of `w9` was never tried | **Right.** Simulations can pass, fail or be inconclusive now |
| 3 | Serious. Ten safeguards about evidence and waivers had no copy | **Right.** Each has one now |
| 4 | Serious. The workspace dropped what a scenario said about a simulation, and a check then blamed the program | **Right.** It is written, or refused |
| 5 | Values that the harness does not know were dropped or read otherwise | **Right.** Every value is checked. See the second look |
| 6 | "Unreadable" is harder than a real disk | **Right, and it stays:** otherwise a gateway goes on from memory. The README says so |
| 7 | The README was wrong about what a failing disk does | **Right.** Corrected |
| 8 | What "too old" means for a gate that is held was not said | **Right.** It is said |
| 9 | The witness could not see a fault that comes one read too late at `check-inputs` | **Right.** It can now. This is the way in which the ADR says W2 could be wrong |
| 10 | A gateway that is held at a write blocks the next request | **Right.** The run is inconclusive, never wrong. Named as a limit |
| 11 | A scenario that nobody had predicted passed in silence | **Right.** It is refused, by name and digest |
| 12 to 16 | What `w13` rests on; that nothing looks at the content of a request's record; slow programs; the order of two lines; versions in the workflow | **Right.** The texts are corrected |

## The second look

The same agent looked at the corrections ([report](data/ai-reviews-2027-01-01/intelligenceos-harness-second-look.txt)). Fifteen findings were answered, and number 5 in part. In 2,060 drawn scenarios without a fault every difference came from one of the points below.

| | Finding | Answer |
|---|---|---|
| B1 | The name of a scenario is used as a path, so a run could write outside its folder | **Right.** Names are checked |
| B2 | Of 2,500 changed scenarios about 130 were taken although the model refuses them, and 292 ended in a Python error | **Right.** With the reviewer's own script, run again by the author: none of either in 2,500 |
| B3 | Without a horizon the two sides assumed different ones | **Right.** It has to be given |
| B4 | Five kinds of scenario where the model is told something that is not so | **Right.** Four are refused. The fifth, ages within a second of the limit, is in the README |
| B5, B6 | `ways.json` belonged to a name and not to a scenario, and one entry could raise a false alarm | **Right.** It names the digest, and that case is refused |
| C | 25 more copies that no scenario noticed. One is no real safeguard | **Right.** Eight of them, as 12 copies, are caught now, among them that every part of the configuration needs an approval. The others are named in the README |

**The reviewer has not seen these last corrections.** All runs, the self-check at both commits and all copies were run again after them.

## Limits of this review

One Linux machine. It read the workflow and did not run it. It drew no scenarios with faults. Author and reviewer are both language models and can miss the same thing.

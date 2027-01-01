---
title: "AI review of the IntelligenceOS campaign's runs, and the answers"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# AI review of the IntelligenceOS campaign's runs, and the answers

The reviewer was an AI agent that wrote neither the model nor the harness nor IntelligenceOS ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the raw runs, the predictions and the code first, and was asked to read [EXP-0118](EXP-0118-intelligenceos-control-runs.md) last. It was told that the author had an explanation for the one miss, and not which. By mistake it read one paragraph of ADR-0076 early, with the result and no explanation; it says so itself. [Its report](data/ai-reviews-2027-01-01/intelligenceos-runs.txt) is kept as it was given. No person has reviewed the runs.

**Its verdict: the runs support the main claim, and prove less than the record suggested.** 616 of 617 scenarios came out as predicted, and the exception is an error of the model. It found no altered, missing or repeated run. **One explanation in EXP-0118 was wrong, and one statement too strong.**

I repeated its five schedules and looked up the two deployments of finding 3 in the raw logs. All of that is as it says. The other numbers are the reviewer's.

| | Finding | Answer |
|---|---|---|
| 1 | The one miss is an error of the model. What hid it is not the rule in the harness that EXP-0118 names, but the thread that the harness stops | **Right, and corrected.** The source of the runtime (tokio 1.54.1) confirms what the reviewer inferred: a request woken by the thread that answers waits in a place from which no other thread may take it. The model is corrected as `+m4`. The harness now says what holding an answer does. **The rule it found idle is not harmless:** in a case that no run had, it holds a third request for no reason. That was an error of the harness, and is corrected |
| 2 | A training can leave half of its record. The checks are told to overlook it, and the page does not say so | **Right, and the most useful for IntelligenceOS.** It is in the [report](intelligenceos-campaign-report.md). I had known that NeuralSurgeon's record comes first, and had not seen what follows from it. No check is changed: a new promise would be a new check, and nobody has made this one |
| 3 | `w6` holds also where a deployment was recorded on evidence that no longer counted. Two such cases are reported by no check | **Right, now stated.** In the two, the program records the weights that it read and that were approved then. Whether that belongs to the gap in `w1` is for the maintainer |
| 4 | What a record *says* is checked by nothing. Four of 13 more damages go unnoticed | **Right, now stated.** A check for it would be new, with new predictions. It is in the [backlog](../99-claude/backlog.md) |
| 5 | Many passes weigh little | **Right, now stated** with its numbers |
| 6 | The checks in the model and in the harness are one reading | **Right, now stated** |
| 7 | One refusal too many after a clock was set back, and a message that sounds like a broken ledger | **Accepted.** The second is in the report. The first errs on the safe side |

**What it recomputed:** all digests, 12,040 ledgers with 85,040 records, every gate, deployment, rollback and request with rules of its own, and every table of EXP-0118.

**What it ran:** 597 scenarios without their faults, all 617 on 13 damaged copies, the scenarios of the control API with the harness's rule switched off, and five schedules of its own. It made the predictions for those five in the same minutes, so they are demonstrations.

**What it could not check:** that nothing ran before the predictions were fixed. All clocks are this machine's.

**The corrections, the model `+m4`, the changed harness and [EXP-0119](EXP-0119-intelligenceos-campaign-triage.md) were not reviewed again.** They change no prediction, run or verdict of the campaign.

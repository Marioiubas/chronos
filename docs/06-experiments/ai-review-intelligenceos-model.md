---
title: "AI review of the model of IntelligenceOS's decisions, and the answers"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# AI review of the model of IntelligenceOS's decisions, and the answers

The reviewer was a separate AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It did not write the posture groups either, which matters for `w6` and `w9`. It got the model before its first commit, and IntelligenceOS's source and programs at both commits. It wrote its own script that runs the real programs, and changed a copy of the model. Its [report](data/ai-reviews-2027-01-01/intelligenceos-control-model.txt) is kept as it was written. [EXP-0114](EXP-0114-intelligenceos-control-model.md) describes the corrected model.

**Its verdict: close to both programs in the order of steps and in the decisions, but W1 was not met,** because one rule was not in the source (finding 2). In 2,400 random runs it found no other difference than those below.

## Findings and answers

| | Finding | Answer |
|---|---|---|
| 1 | A record from Chronos, or about a simulation, that does not say so counted as real evidence in the model, and no check spoke. The real program refuses it. **The error was in Chronos's favour** | **Right.** Such a record has to satisfy the contract for simulations or is false, and `w6` and `w9` look at source and subject |
| 2 | A new greatest age made the approval of the policy void, in the model and in `w3`. The source excludes it | **Right.** Only the models are compared now |
| 3 | One test failed in the copy | **Right, the test was wrong.** It is corrected |
| 4 | A rollback of a name that was never deployed ends with status 2, not 1 | **Right.** Every status is compared with the real programs now |
| 5 | A second gateway that is killed while it starts took the running one with it | **Right.** Corrected |
| 6 | The real program reads the clock before it opens the ledger, the model when it reads the evidence. An evaluation that gets too old in between would be recorded | **Right in part.** In the case given, both real versions refuse, as the model did. They record only if they are stopped right before the evidence is read. There the model was wrong, and is corrected |
| 7 | `w17` judges at `209ae9f` what nobody can ask there | **Right.** It is no promise there, and the limits say so |
| 8 | A deployment called `auto` was followed; the real gateway never does | **Right.** Corrected |
| 9 | `train` can leave a second record, for NeuralSurgeon, which a gate counts | **Right.** Not modelled. The limits say so, and a file with both is refused |
| 10 | The reader took names that the real program refuses | **Right.** It refuses them too |
| 11 | `w13`, `w14` and `w15` were promised at `209ae9f` already. `w1`'s "at that moment" is the ADR's reading | **Right.** Marked so |
| 12 | What the checks cannot see: `w12` has nothing to look at in `f9a021b`; no check looks for a wrong no | **Right.** `w9` has a second half now: a gate must not fail for a simulation alone. The rest is in the limits |
| 13 | The subject of a request without a task; a ledger that can be neither read nor written gives another reason | **The first is corrected.** The second stays: both answers are 503 |

**Of its 120 own errors, 27 were noticed by no test.** Most have a test now, and those of the minimiser were put in again to see it. The others change nothing that can be seen.

## The second look

The same agent looked at the corrections ([report](data/ai-reviews-2027-01-01/intelligenceos-control-model-second-look.txt)). Most were right, and it agreed with the answer to finding 6. In 640 new random runs 2 differed, by an error of its script.

| | Finding | Answer |
|---|---|---|
| A | A starting gateway reads the clock before it opens the ledger, the model after it. 25 of 58 random starts with a clock that jumps differed | **Right.** Corrected. In 520 new runs with jumping clocks, 144 of them starts, none differs |
| B | After the first correction `w6` and `w9` could blame a right answer, if the clock jumps twice while a gate looks | **Right, a false alarm.** They know every time that the clock showed since the program began |
| C | The new half of `w9` was silent if there is no other evidence, or none that is conclusive | **Right.** It speaks if a gate fails and nothing but a simulation did |
| D | Two training runs of one model with different names for NeuralSurgeon: the older record stays, and the gate counts it | **Right, and not modelled.** The limits say so. With one name the model agrees with the real programs |
| E | That `w15` is promised at `209ae9f` is arguable for requests: no sentence speaks of them | **Right.** EXP-0114 says that the promise is about a promotion. The check keeps one flag for both |

**The reviewer has not seen these last corrections.** The comparison and the damaged copies were run again after them.

## Limits of this review

One Linux machine. Real language models, prices, streaming, signatures, loss of power and a waiting lock were not looked at, nor whether the repair at `f9a021b` is good. Author and reviewer are both language models and can miss the same thing.

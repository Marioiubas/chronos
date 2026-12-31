---
title: "AI review of the model of Constellation's executor, and the answers"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# AI review of the model of Constellation's executor, and the answers

The reviewer was a separate AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the model before its first commit and Constellation's source at both commits. It wrote its own program that runs the real executor, and changed a copy of the model. Its [report](data/ai-reviews-2026-12-31/constellation-model.txt) is kept as it was written. [EXP-0108](EXP-0108-constellation-executor-model.md) describes the corrected model.

**Its verdict: "I found no difference between the executor model and the real executor. The errors are in the checks."** Its program ran 34,000 random cases at each commit, and all agreed.

## Findings and answers

| | Finding | Answer |
|---|---|---|
| 1 | `k6` failed at `f38e3d1` where the documents allow it: memory of an earlier run that the device had too little memory to free. 75 of 30,000 cases | **Right, a false alarm.** A refusal is now kept apart for old memory and for the run's own |
| 2 | No check noticed the use of a device that was in quarantine since an earlier run | **Right.** `k7` asks it |
| 3 | No check noticed the use of a device after it ran out of memory in the same run | **Right.** `k7` asks it |
| 4 | `k3` was silent when a run failed without any fault, and counted devices where the limit counts recoveries | **Right, both.** It counts failed tries |
| 5 | `k9` did not ask whether the report names the right fault | **Right.** It does at `f38e3d1`, where that is promised |
| 6 | The exit status of a task is promised at `0a79ab6` too, and an old `report.txt` that stays was not noticed | **Right.** `k10` is new, and `k8` asks about the report |
| 7 | `k1` could not see a late result that is used, if the value came out right | **Right.** It looks at what is read |
| 8 | A small file could keep the checker busy for ever | **Right.** Each value is worked out once, and an operation has at most 8 inputs |
| 9 | The reader accepted files that say nothing or something that cannot happen; and a run that the horizon cuts passed without a word | **Mostly corrected.** Empty workloads, and a full disk or a kill without a task, are refused. `commands_not_over` is a new number. Two faults on one call stay allowed: the first in the file strikes, and the real program was compared in such cases |
| 10 | Some texts said more than the model does | **Right.** They are in the limitations now |

Of its 37 damages to the model, seven that change its behaviour were noticed by no test. All seven are noticed now.

## The second look

The same agent looked at the corrected checks ([report](data/ai-reviews-2026-12-31/constellation-model-second-look.txt)). "The new rules raise no false alarm in anything the real program did in my scenarios." The rest was mostly in the tests.

| | Finding | Answer |
|---|---|---|
| 1 | Nine damages to the new rules were noticed by no test | **Right.** Each has a control now, most of them from its traces. So has a tenth that raised a false alarm only at `0a79ab6` |
| 2 | `k7` fails at `0a79ab6`, and the ADR says "Held" | **Right.** It is a consequence of T3. The ADR says so now |
| 3 | A check is silent (a) when the only device fails after the work is done, and the run fails with it; (b) when a task is killed late and an old report stays; (c) when a copy is taken of what failed work left; (d) when a report names a device twice; (e) when a report is missing after an infinite output | **(a) and (b) are corrected,** in `k3` and `k8`. (c) to (e) are in the limitations |
| 4 | A fault after the last command can never strike | **Right.** The reader refuses it. A number that is too high shows in `faults_that_struck` |
| 5 | EXP-0108 said that the reviewer found T7 on its own, and it had read the scenario file | **Right.** Corrected |

**The correction of (a) was wrong at first.** The new rule called a run finished that had not begun: its only device failed while old memory was freed. The comparison with the real program showed it in 1 of 10,981 cases. It was corrected, and the case is a control now. The reviewer has not seen this last version.

## Limits of this review

One Linux container, no GPU. The packaged commands, Constellation's real task program, several threads and real devices were not looked at. Author and reviewer are both language models and can miss the same thing.

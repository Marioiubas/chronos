---
title: "AI review of version 3 of the campaign file, and the answers"
type: experiment
status: verified
created: 2027-01-02
updated: 2027-01-02
tags: [chronos]
---

# AI review of version 3 of the campaign file, and the answers

The reviewer was an AI agent that had written none of it ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the rule in [ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2027-01-02-what-nobody-saw) and the code at `0595d52`, and not my conclusions. [Its report](data/ai-reviews-2027-01-02/campaign-version-3.txt) is kept as it was given. No person has reviewed the change.

**Its verdict: versions 1 and 2 keep their results exactly, but the new version still let things pass.** It found three errors in the code and weak spots in the rule. Ten of 15 broken lines were noticed by no test.

| | Finding | Answer |
|---|---|---|
| 1 | An exit code that is left out passes in silence | **Right, and wider than it said.** No run of the two ComputeMesh campaigns has an exit code, and no record named that ([EXP-0124](EXP-0124-what-campaigns-passed-over.md)). An exit code is now missed if the run's own outcome says that the job ended |
| 2 | Two false gaps about exit codes | **Right, corrected** by the same rule |
| 3 | The line of an item can count too few runs | **Right, corrected.** A check that no run of the model judged is counted too |
| 4 | `not_exercised` is a way out where only some runs of the model judged | **Right.** It can be a true answer, so it leaves no gap, but every version now names it |
| 5 | A check that no run of the model judged can vanish | **Right, the rule is stricter now:** everything that the prediction names has to be seen or stand in the list |
| 6 | `verify-evidence` does not compare the list with the campaign file | **Right, it does now.** It still cannot notice gaps that somebody removes from the report and the manifest together. Only a new comparison of the runs shows that, as before |
| 7 | An item covers every platform | **Right.** Each item now names its platforms |
| 8 | `exit-code` is accepted where there is none | **Right, now refused** |
| 9 | Times in ticks can never be seen and had to be listed | **Right, they are left out** |
| 10 | Four sentences were untrue or out of date | **Right, corrected** in ADR-0074. Version 1 now also names a missing fault |
| 11 | Ten of 15 broken lines are noticed by no test | **Right.** I broke 23 lines of the corrected code, with the same kinds of fault among them, and a test notices each ([list](data/exp-0124/changed-copies.txt)) |

**What it checked and found right:** the exit status, reports and verdicts of all 15 campaigns and of 160 damaged ones are the same in the old and the new build.

**The corrections were not reviewed again.**

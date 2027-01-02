---
title: "AI review of the campaign on ComputeMesh 1.7.0, and the answers"
type: experiment
status: verified
created: 2027-01-02
updated: 2027-01-02
tags: [chronos]
---

# AI review of the campaign on ComputeMesh 1.7.0, and the answers

The reviewer was an AI agent that wrote neither the model nor the harness nor ComputeMesh ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the program, the raw runs and the code, and not my conclusions: [EXP-0123](EXP-0123-computemesh-1.7.0-campaign.md) was not written yet. [Its report](data/ai-reviews-2027-01-02/computemesh-1.7.0.txt) is kept as it was given. No person has reviewed the campaign.

**Its verdict: the repair of C1-1 holds in everything that was run.** But one way to lose a service is left, and the evidence is narrower than "nine scenarios".

I repeated finding A1 myself. For B1 I have the same numbers for the old release from the campaign's own control. The other numbers are the reviewer's.

| | Finding | Answer |
|---|---|---|
| A1 | After a failed stop, the clean-up of finished jobs deletes the service for good | **Right, and the most important.** Lost in 8 of 8 [trials of mine](data/exp-0123/after-review/retention-trials.txt), and never in 5 without a stop. Neither ADR-0078 nor the model mentions the clean-up. It goes to ComputeMesh |
| A2 | A service that 1.3.0 had lost stays lost if 1.3.0 was restarted once more before the upgrade | **Right, no broken promise.** The documents name it. It is in the [report](computemesh-1.7.0-report.md) as a hint |
| B1 | Only three of the nine scenarios show the fault on the old release in runs that count | **Right, now stated** in EXP-0123. The campaign file asked for more than that, and it may not change |
| B2 | The fault itself can end a run as "inconclusive" instead of "fail" | **Right.** The same point was already noted for a next harness after the review of EXP-0069. It is still open |
| B3 | Nothing asks if a service that came back is ready and alive | **Right, now stated.** The reviewer checked all 310 runs: all were. For a next harness |
| B4 | Limits of single checks. `durable` is not recorded | **Right.** For a next harness |
| B5 | EXP-0122 explains two scenarios by the model only | **Right, corrected there.** In the real control the stop was lost in both |
| B5 | ADR-0078 says "told after one" wait | **Right for one stop.** A second one at the same time waits for two |
| B5 | `run.sh` ends processes by pattern, and the summary of the control names 1.7.0 | **Right.** The campaign names this revision of the harness, so it stays. For a next one |
| B6 | The model lacks the clean-up, and a comment about `flush` is wrong | **Right.** The comment is corrected. The clean-up needs a new model name, and waits for ComputeMesh's answer |

**What else it tried on the real program,** three times each, all as documented: an ordinary stop of the coordinator, a disk that is really full, two services stopped at once, two stops of one service, a batch job of 200 tasks, a job that depends on another, and a worker that is killed too.

**What it changed by accident:** one trial wrote a small file into a folder of the control's raw runs. It said so, and I removed the file. The records kept here were copied before that, and the reviewer found them equal to the raw ones.

**What it did not try:** macOS, Windows, several hosts, a power cut, and the limit of 168 hours.

**The corrections were not reviewed again.** They change no prediction, run or verdict of the campaign.

---
title: "AI review of the Constellation campaign's runs, and the answers"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# AI review of the Constellation campaign's runs, and the answers

The reviewer was an AI agent that wrote neither the model nor the harness nor Constellation ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the raw runs, the predictions and the code first, and read [EXP-0111](EXP-0111-constellation-campaign-runs.md) last. [Its report](data/ai-reviews-2026-12-31/constellation-runs.txt) is kept as it was given. No person has reviewed the runs.

**Its verdict: the data are sound, and they prove clearly less than the record suggested.** In these 246 schedules the real executor behaved as the model said. It found no wrong prediction, no altered file and no new fault of Constellation. **Two statements in EXP-0111 were wrong,** and several limits were missing.

I repeated the trials behind findings 1 to 4 in a copy of my own ([what came out](data/exp-0112/after-the-review/trials.txt)). All of them hold.

| | Finding | Answer |
|---|---|---|
| 1 | "The two damages that nobody notices seem to change nothing" is wrong. After an error that is no device's fault, the first frees memory that work still uses, and the second hides a device fault | **Right, and corrected.** I had only read the source. The scenario format cannot place such an error |
| 2 | The harness sets the prices so that failed devices are never the cheapest. So most passes of `k7` could not have failed | **Right, and the heaviest.** With prices that know nothing of faults, a damaged executor fails `k7` in 86 schedules instead of 10. **The undamaged one still fails nothing but T7 there.** So the hole is in the setup, and hid no fault |
| 3 | `k4` is another rule at each commit, so "141 before, 7 after" is mostly the changed rule | **Right, and corrected.** With one rule it is 19 and 7. The 401 passes that could have failed become 282 |
| 4 | Some mechanisms can be taken out and no schedule notices. One of them corrupts results without any fault | **Right, now stated.** Constellation's own tests notice most of them, but not that one. It is in the [report](constellation-campaign-report.md) |
| 5 | Six parts of the repairs are needed by no schedule | **Right, now stated.** Constellation's tests hold one of the four that I tried |
| 6 | Three rows of the damage table differed because unlike things were compared | **Right.** The causes are now in EXP-0111 |
| 7 | "It is no failed check either" is wrong for three of five damages | **Right, and corrected.** I counted two of the three again |
| 8 | The scripted and the CPU device give the same records, so the runs are about 480 results and not 989 | **Right, and corrected** |
| 9 | 104 of 625 faults can be taken out with the same result. In 14 schedules a fault changes nothing but its own answer; EXP-0110 names three of them | **Accepted,** not counted again. The list is in its report |
| 10 | The digest of the program is copied from the campaign file and then compared with it | **Right, now stated.** That check cannot fail. The programs on this machine did have those digests |
| 11 | Smaller limits | **Accepted,** the main ones are now stated |

**What it checked itself:** all 9,890 raw logs with a judge of its own, 1,030 digests, every schedule once more on the original programs, 66 damaged or changed copies, 625 schedules with one fault less, and 15 schedules of its own.

**What it could not check:** that the predictions were public before the runs, other than by this machine's clock and git records; and that no run was repeated or left out.

**Two of its proposals are not done.** Prices that know nothing of faults, and new schedules for the holes, would need another revision of the harness and new predictions. The campaign is fixed. They are in the [backlog](../99-claude/backlog.md) for the owner's word.

**The corrections and [EXP-0112](EXP-0112-constellation-campaign-triage.md) were not reviewed again.** They change no prediction, run or verdict.

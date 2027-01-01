---
title: "AI review of the campaign on CodeProof's repaired log, and the answers"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# AI review of the campaign on CodeProof's repaired log, and the answers

The reviewer was an AI agent that wrote neither the model nor the harness nor CodeProof ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the program, the raw runs and the code, and read [EXP-0120](EXP-0120-codeproof-repaired-log-model.md) and [EXP-0121](EXP-0121-codeproof-log-repaired-campaign.md) last. [Its report](data/ai-reviews-2027-01-01/codeproof-log-repaired.txt) is kept as it was given. No person has reviewed the campaign.

**Its verdict: the main result holds.** With a reader of its own it found no broken promise in any of the 820 raw runs, and nothing hidden by the run that could not be judged. **But the campaign missed one promise that CodeProof does not keep, and some of its evidence shows less than it said.**

I repeated findings 1, 2 and 8 myself. All are as it says. The other numbers are the reviewer's.

| | Finding | Answer |
|---|---|---|
| 1 | A killed writer's lock stops others on the same host when `HOSTNAME` differs between them | **Right, and the most important.** With [my own script](data/exp-0121/after-review/host-name-trials.sh) I get the same. The model has no host names, and I had written the promise into the ADR without asking what "the same host" means to the program. It goes to CodeProof |
| 2 | The fixed side of `CPL-2` never reaches the repaired code | **Right, and corrected.** The entry has a new scenario. A new test asks of all four entries that the repair is really used |
| 3 | Two controls that saw nothing were replaced, and this was not told | **Right, now told** in EXP-0121, ADR-0077 and the description of codeproof#63. The harness's README still says that the named check "failed each time"; the campaign names that revision, so it stays. The campaign file also counts 14 such scenarios where there were 15. It may not change any more |
| 4 | `l10` never looks at what a decision file holds | **Right, now stated.** The reviewer checked all 458 files in the data. A next harness should do it: it is in the [backlog](../99-claude/backlog.md) |
| 5 | `l8` believes every message that something was left | **Right, now stated.** Also for a next harness |
| 6 | `l2` had something to catch in 21 of 82 scenarios | **Right, now stated** |
| 7 | Some promises have no scenario | **Right, now stated.** The reviewer tried most of them on the real program and found nothing |
| 8 | A checkpoint can sign an entry that is then taken back | **Right.** It needs an error of the disk in that moment, so it is rare. It goes to CodeProof |
| 9 | Wording, here and in CodeProof's documents | **Accepted.** CodeProof's part is in the [report](codeproof-log-repaired-report.md) |

**What it tried on the real program:** more than 80,000 commands with kills and signals at random times, a disk that is really full, a file-size limit at every byte, wrong clocks and odd lock files. No log was damaged, and no reported entry was lost.

**What it did not try:** network file systems, a power cut, several hosts, and other systems than Linux.

**The corrections were not reviewed again.** They change no prediction, run or verdict of the campaign.

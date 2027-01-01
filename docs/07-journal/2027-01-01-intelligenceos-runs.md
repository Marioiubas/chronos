---
title: "2027-01-01 — The runs of IntelligenceOS"
type: journal
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# 2027-01-01 — The runs of IntelligenceOS

## Done

- W4 of [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md): 12,040 runs of the real program ([EXP-0118](../06-experiments/EXP-0118-intelligenceos-control-runs.md)).
- 616 of 617 scenarios decide as predicted at both commits. One does not.
- Every step of the first run of each scenario was compared with the model, not only the end.
- The scenarios ran on 98 damaged copies of the program: 73 are noticed, 25 are not.

## Learned

- **Two models that agree can share a mistake.** The author's and the reviewer's were written apart, and both let a request wait until the answer before it was out. Both had read the lock in the source, and neither had asked when it is let go.
- **A tool that decides for the program hides what the program does.** The harness holds back a request that is waiting already, because which one goes first is otherwise a matter of luck. The model took that rule for the program's. (Wrong, as the [review](../06-experiments/ai-review-intelligenceos-runs.md) showed: the rule changed nothing here.)
- **Agreement at the end can hide a difference on the way.** Two more scenarios take other steps than the model and end alike. Only the comparison of every step shows them.
- **The first version of the step comparison was wrong, and not the program.** Three times it named differences that were its own.

- **Many scenarios are not the same as broad ones.** 617 scenarios leave 25 of 98 safeguards unasked, and a few dozen hand-made ones ask 23 of these. The search varies *when* things happen, and hardly *what* the evidence looks like.

## Next

W5 on the owner's word: an independent AI review of these runs.

## AI assistance

Claude Code ran the campaign, compared the results and wrote this record. The owner decided to start W4.

---
title: "2027-01-01 — Predictions for how IntelligenceOS decides"
type: journal
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# 2027-01-01 — Predictions for how IntelligenceOS decides

## Done

- W3 of [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md): 617 scenarios and 1,204 predictions, fixed before any run ([EXP-0117](../06-experiments/EXP-0117-intelligenceos-control-predictions.md)).
- A first version was written, reviewed and **replaced before it ran**. The [AI review](../06-experiments/ai-review-intelligenceos-predictions.md) expected about a quarter of it not to come out.
- The model has a third revision, `+m3`. The harness was corrected in its draft pull request.
- 516 neighbours of the new scenarios ran on the real program: 998 of 998 runs end as the corrected model says.

## Learned

- **Agreement shows only what was asked.** 1,360 runs of the harness and 3,796 random ones had agreed with the model, and five errors of the model and several of the harness were still there. None of those runs had three requests waiting at once, or a command that reads while the ledger is unreadable.
- **A second model finds what more runs of the first cannot.** The reviewer wrote one from the program's source alone, and looked where the two differ.
- **A stand-in has opinions.** Ours always gave the later evaluation the better answers. Nobody had written that down, and it decided 180 predictions.
- **A fault that strikes need not matter.** In 82 scenarios the faults together change nothing. Counting only strikes hides that.
- **Reviewing before the runs was cheap.** After them, each of these would have been a discrepancy to explain, with the temptation to change a prediction.

- **A correction can weaken a tool.** To silence four messages, the harness's check of itself was told to excuse two texts. It then excused a broken driver too. The second look found it with a driver broken on purpose.
- **"Nobody has tried it" includes what a tool tries by itself.** The harness makes 12,859 changed runs when it checks itself, and one of them was a scenario of the campaign.

## Next

W4, the runs, on the owner's word.

## AI assistance

Claude Code wrote the predictions, the corrections and this record. Another AI agent reviewed them. The owner decided to go on with W3.

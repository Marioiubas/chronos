---
title: "2027-01-01 — A model of how IntelligenceOS decides"
type: journal
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# 2027-01-01 — A model of how IntelligenceOS decides

## Done

- IntelligenceOS's pull request 21 is merged, on the owner's word. The ten findings are public in [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md).
- W1 of that campaign: a model of how IntelligenceOS decides from its ledger, at two commits, with 18 checks and 29 scenarios ([EXP-0114](../06-experiments/EXP-0114-intelligenceos-control-model.md)).
- A comparison with the real programs: 2,438 runs, no difference.
- An [AI review](../06-experiments/ai-review-intelligenceos-model.md) and the corrections it asked for.

## Learned

- **A model and its checks can share an error, and then neither shows it.** Both said that a new greatest age makes an approval void. The source says the opposite. Only the real program, run by somebody else's script, could tell.
- **The worst error was in our own favour.** In the model, a record from Chronos that did not say "simulation" counted as real evidence. The real program refuses it.
- **Compare the exit status too.** The words agreed where the status did not.
- **A script that compares can be wrong in time.** It let a held program go on too early, and the model looked wrong.
- **Correcting a check can make it wrong the other way.** After the model read the clock at the right place, two checks could blame a right answer. The second look found it.
- **Looking and recording in one transaction is not everything.** It catches a newer record. It does not catch a file or a clock that changes.

## Next

The owner decides about W2, the harness in IntelligenceOS.

## AI assistance

Claude Code wrote the model, its tests and this record. Another AI agent reviewed it. The owner decided to build it.

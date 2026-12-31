---
title: "2026-12-31 — Predictions for Constellation's executor"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — Predictions for Constellation's executor

## Done

- K3 of [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md): 246 fault schedules, 474 predictions and four campaign files, committed before any run ([EXP-0110](../06-experiments/EXP-0110-constellation-predictions.md)).
- An [AI review](../06-experiments/ai-review-constellation-predictions.md) in three rounds, and the corrections. The first 388 predictions did not change.
- The model did not change. The repository's Java part did not change.

## Learned

- **A right prediction can carry a wrong explanation.** The checks said correctly that something fails, and the description blamed the wrong known fault. No test noticed, because the test used the same rule on both sides.
- **"Nobody has tried this" needs a list.** Only what was kept can be compared.
- **Damaging the model shows what the scenarios cannot see.** Three repaired paths could have been broken without any scenario noticing.
- **A counter that is never compared shows nothing.** Allowing no recovery at all looked like the way to show a miscounted one. It is not: the count is only read after a further fault.
- **A space whose commands do not fit its devices is refused.** The test that chooses scenarios skipped such points in silence; the search did not.

## Next

The owner decides about K4: 9,890 runs of the real executor.

## AI assistance

Claude Code wrote the spaces, the rule, the predictions and this record. Another AI agent reviewed them. The owner decided to start it.

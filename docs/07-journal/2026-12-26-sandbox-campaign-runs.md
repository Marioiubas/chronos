---
title: "2026-12-26 — 1,320 runs and no surprise"
type: journal
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# 2026-12-26 — 1,320 runs and no surprise

## Done

- S4 of ADR-0070: the 46 scenarios ran ten times each on GitHub, at the three commits. All 1,320 runs agree with their predictions ([EXP-0090](../06-experiments/EXP-0090-sandbox-campaign-runs.md)).
- A test compares all of them again, so that no prediction or run can change unnoticed.

## Learned

- **A perfect result has to be doubted first.** It could have meant that the comparison was blind. One falsified result and one missing run showed that it is not.
- **A model can find a fault before a trial does.** Three failures were known from the model alone, and the real program then showed each in ten of ten runs.
- **Choosing safe scenarios has a price.** Everything where two steps nearly coincide was left out, so that a result means something. That is also where faults like to be.
- **Say beforehand what might go wrong.** Three scenarios had 10 to 20 ms to spare. That was written down before the runs, so nobody would have had to argue about it afterwards.

## Next

S5 on the owner's word: a review by somebody else, and the report.

## AI assistance

Claude did this work and wrote this entry. No person has reviewed it.

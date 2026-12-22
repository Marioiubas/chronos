---
title: "2026-12-22 — One ComputeMesh model"
type: journal
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# 2026-12-22 — One ComputeMesh model

## Done

- U2 of [ADR-0063](../05-decisions/0063-one-computemesh-services-model.md): the branch
  `claude/computemesh-1.3.0-rc.9-campaign` is merged. `rust/src/computemesh/version.rs`
  holds the names and the rule table; the scheduler, coordinator, worker and checker ask
  for a rule, never for a version.
- U3, the documents, in the same commit. The merged code already cites ADR-0060 and
  ADR-0061, so the renumbering could not wait.
- Results: [EXP-0066](../06-experiments/EXP-0066-one-model-same-outputs.md).

- U4: EXP-0064's 14 pairs are tests, `rust/tests/model_pairs.rs`. They now compare every
  replica start, not only how many there were.

- [ADR-0064](../05-decisions/0064-computemesh-rc9-service-checks.md) drafted: s1 to s6 for rc.9. Trying the
  design first showed that s6 finds an error in our rc.5 to rc.9 model that every rc.9 check misses.

## Learned

- The 710 recorded outputs all matched on the first full run, and one random scenario in
  about 750 still differed. Matching the recorded cases does not cover what nobody
  recorded.
- The difference was a flaw in the old checker. Keeping it was right here: a merge that also
  corrects things can no longer be checked by "nothing changed".

## Next

ADR-0063 is complete. ADR-0064 waits for the owner's two answers. The independent review of
the rc.9 model and harness is still open.

## Student explain-back

Not assessed.

## AI assistance

Written by Claude Code. The student should be able to explain why a known flaw was kept,
and what the random scenarios add to the baseline.

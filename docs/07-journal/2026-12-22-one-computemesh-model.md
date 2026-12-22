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

## Later the same day: ADR-0064 accepted, C1 built

- The owner accepted ADR-0064 with both recommended answers. `computemesh-1.3.0-rc.9+m2`
  now runs.
- The random scenarios earned their place. The six problems of the trial came from
  scenarios somebody chose. Random ones found five more checker errors, a wrong default
  (60 s for 300 s), and a possible defect in ComputeMesh (C1-1 in the ADR).
- Most of what they reported was the checker's fault. Each report was traced to the
  source before anything changed, and one kind was left failing, because the document
  does not settle who is right.

## C2: the predictions

- Ten scenarios and 22 predictions for `computemesh-1.3.0-rc.9+m2`
  ([EXP-0067](../06-experiments/EXP-0067-computemesh-rc9-m2-predictions.md)), committed before
  any real run. The scenarios were committed first, so each prediction names a clean revision.
- Moving each fault by a tick or two showed one scenario on a race the model cannot resolve.
  It is better to know that before the real runs than to explain it after them.

## C3 proposed

- [ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md) drafted, for the owner to answer. Nothing was
  built or run.
- The one-tick race looked like a reason to widen a prediction. The real rc.3 runs already recorded show
  restarts 15.5 s after the crash, far from it. The race comes from network delay in the model. Old evidence answered a new question.
- A scenario with random commit failures allows almost any result, so a real run of it would prove
  nothing. A failure at a known time would.

## C3a: predictions for ComputeMesh 1.3.0

- The owner accepted ADR-0065. The model has the name `computemesh-1.3.0` and a disk that can be held; 23
  predictions are committed before any real run
  ([EXP-0068](../06-experiments/EXP-0068-computemesh-1.3.0-predictions.md)).
- The first idea for `service-stop-while-held` could not have been run for real: two commits that are a tick apart in
  the model are milliseconds apart on a machine. The worker now joins after the disk is held.
- I expected s2 to be tested when the coordinator restarts after an unhealthy kill. It is not: the
  new coordinator has forgotten the backoff. The test corrected the description.
- Five ways of breaking the held disk were tried in a scratch copy, and the tests caught each.

## C3b: the harness for ComputeMesh 1.3.0

- Draft pull request computemesh#36, with 23 scenarios on the published release and one trial run of each, here and
  in CI ([ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md), "C3b as built").
- The first trial of `service-start-fails` contradicted a prediction. The prediction was right: my judge
  had missed starts that fail faster than it samples, and added their waits together.
- C1-1 happened on the real program. Seeing it also made it smaller: with one replica the service simply
  ends stopped, although its user was told that the stop had failed.
- A compiled Python file got into the first commit, and a second commit removes it.

## C3c: 230 real runs on Linux

- Ten runs of each scenario: all completed, and none contradicted a prediction.
- A perfect result needs its own check. The records all differ, a second judging agreed, and the restart
  times lie well inside the limits rather than on them.

## C3d: the same 230 runs on the Mac

- Same harness, the macOS build, four lanes at once on a busy machine: the verdicts equal those of Linux.
- Two platforms agreeing says the predictions do not depend on the platform. It does not say the
  model is right about what neither run can observe.

## C3e: the record

- [EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md) holds the result and all 460 observations.
- Reading ComputeMesh's own failure document settled what C1-1 is: it says that such a stop does not survive a
  restart, and it does. A run without a discrepancy can still contain a defect, if the model predicted it.

## C1-1 reported

- Draft [computemesh#42](https://github.com/Marioiubas/computemesh/pull/42): three failing tests, no fix. Writing them
  showed more than the campaign did: batch jobs and 1.4.0 are affected too.
- A failing test must also be able to pass, or it proves nothing. A trial change made all three pass.
- The same check caught a bad CodeProof rule, which would have blocked even a correct fix.

## Phase 2 proposed

- [ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md) proposes a shared toolkit. Nothing is built.
- Before writing it, each batch check was switched off in turn. For ten of 15, every test still passed. The
  checks may be right, but nothing would tell us if one stopped working.
- `minimize` left three replicas where one was enough, and could not remove a held disk that had nothing to do
  with the failure.

## Next

The owner decides on ADR-0066.

ComputeMesh's maintainer decides whether code or document changes. The independent review of the rc.9 model
and harness is still open.

## Student explain-back

Not assessed.

## AI assistance

Written by Claude Code. The student should be able to explain why a known flaw was kept,
and what the random scenarios add to the baseline.

---
title: "ADR-0063 — One ComputeMesh services model for rc.3 to rc.9"
type: adr
status: accepted
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# ADR-0063 — One ComputeMesh services model for rc.3 to rc.9

**Status: accepted** by the owner on 2026-12-22 ("Accept ADR-0063 and start the
baseline"), with the four questions answered as recommended:

1. One model with a rule table.
2. The text of rc.4 to rc.9 service traces may change; their predictions and
   invariant reports may not.
3. The merge goes into `claude/blissful-gates-63nq3i`.
4. The other line's ADRs are accepted on integration, for the models only.

**Progress.**

- **U1, the baseline, is done**
  ([EXP-0065](../06-experiments/EXP-0065-baseline-before-the-merge.md)): 710 outputs of
  494 commands, reproduced by both unmerged builds. It added probe scenarios, because
  the recorded ones missed two rules, and they found one more difference between the
  models: how a replica's run is timed. §1's table now has a row for it.
- **U2, the merge and the rule table, is done**
  ([EXP-0066](../06-experiments/EXP-0066-one-model-same-outputs.md)): all outputs match,
  now 718 with eight added from the old build. Random scenarios found one difference the
  baseline had missed. It was removed by keeping the old behaviour.
- **U3, the documents, is done** in the same merge commit, because the merged code already
  cites ADR-0060 and ADR-0061.
- **U4, the record, is done**: `rust/tests/model_pairs.rs` runs EXP-0064's 14 pairs under
  rc.3 and rc.4 on every `cargo test` ([EXP-0066](../06-experiments/EXP-0066-one-model-same-outputs.md)).
  With it this ADR's work is complete. The independent review is still open.

It carries out steps G2 and G3 of
[ADR-0059](0059-computemesh-1.3.0-rc.9-campaign.md), which stopped because each line
had its own services model. The questions the owner answered are at the end.

## Context

- **Two models of one system.** This branch holds the rc.3 model (health checks,
  endpoints, checks s1 to s8). The branch `claude/computemesh-1.3.0-rc.9-campaign`
  holds rc.4 to rc.9 (held dispatch, failed starts, the `restarts` bounds). Each has
  predictions already compared with real runs, so neither may change what it
  predicted.
- **They agree where they overlap.**
  [EXP-0064](../06-experiments/EXP-0064-two-services-models-compared.md) compared
  them:
  - batch traces are identical;
  - in all 14 service scenarios both can express, outcomes, starts and every shared
    measurement and check are the same;
  - only `restarts` differs, by the one rule rc.4 changed.
- **They read each other's evidence.** Both builds recompute all 38 rc.9
  differentials byte for byte.
- **A plain merge does not work.** 18 files conflict, 12 of them Rust.
- **Why it matters.** A fix or a new check must now be written twice. rc.9 has no
  check of endpoints or health, although this branch already has those checks.

## Decision

### 1. One model, with a table of version rules

There is one scheduler, coordinator, worker and checker. A version name selects a row
of explicit rules; the code asks for a rule, never for a version.

| Rule | rc.3, rc.3+m2 | rc.4 | rc.5 | rc.6 | rc.7 | rc.9 |
|---|---|---|---|---|---|---|
| `restarts` also counts lost workers and coordinator restarts | no | yes | yes | yes | yes | yes |
| A replica is stored as running once it is dispatched | no | yes | yes | yes | yes | yes |
| `Assign` waits until the start is on disk | no | no | yes | yes | yes | yes |
| A dispatch lost before sending counts no restart | no | no | no | yes | yes | yes |
| A process that never started counts no restart | no | no | no | no | yes | yes |
| A run is timed, for the 60-second reset, at | the worker | dispatch | dispatch | dispatch | dispatch | dispatch |
| Check on `restarts` | `s8` | `s3` | `s3b` | `s3b` | `s3b` | `s3c` |
| Checks s1 to s6 | yes | no | no | no | no | no |
| The prediction includes `exit-code` | no | yes | yes | yes | yes | yes |

- 1.2.1 has no services and no `exit-code`. `s1` at coordinator restarts stays with
  `+m2` ([ADR-0054](0054-computemesh-rc3-model-revision-2.md)).
- The other line also has an rc.3 name, batch only and with `exit-code`. No
  prediction under it is recorded there, so this branch's rc.3 is kept.
- ComputeMesh times a run at the worker (`duration_ms`), so this branch reads it
  correctly. The other line's rc.4 ADR records its way as an approximation. The two
  differ only for runs within about two ticks of 60 seconds. The rc.4 to rc.9 names
  keep the approximation, because a name's behaviour never changes; a later revision
  such as `+m2` can correct it.
- Two check names look alike and mean different things: `s3-endpoints-ready` (rc.3)
  and `s3-restart-accounting` (rc.4). Both keep their full names.

### 2. The rule for "nothing changed"

A baseline is generated from the two parent commits **before** any merge and
committed as SHA-256 sums. The unified build must reproduce it exactly:

| Output | From |
|---|---|
| Every prediction committed on either branch, 1.2.1 to rc.9 | the committed files |
| The 57 rc.4 to rc.7 predictions, whose recorded copies are only on the owner's Mac | the other line's build; EXP-0062 showed its line reproduces them |
| Invariant reports of every scenario file | both builds |
| Traces of every batch scenario and of rc.3 services | both builds |
| Every differential whose observations are committed | the committed files |
| Probe scenarios for what those files do not reach (added in U1) | both builds |

If one output differs, the merge is wrong. The output is not re-recorded, and
a difference that cannot be removed comes back to the owner.

**One exception, for question 2 (allowed, but not used).** U2 found that it cannot be used:
an invariant report holds its trace's SHA-256, so a trace cannot change without its report.
Both wordings are kept, chosen by the version, and no trace changed. What was allowed:

The two lines word service events differently in
traces. rc.3's service traces are recorded by hash and none for rc.4 or later
is, so this branch's wording is used for all. The text of rc.4 to rc.9 service
traces then changes. Their predictions and invariant reports do not.

### 3. Scenario and evidence files

- **Both spellings of a replica's exit are read**: a `replica-exit` fault and an
  `exit` workload entry. Neither set of files is rewritten, because each prediction
  records its scenario file's SHA-256. New files use the fault.
  (As built, each name reads the spelling its line had: the fault for rc.3, the workload
  entry for rc.4 to rc.9. The next point requires it.)
- **A name accepts only what it accepts today.** `health` under an rc.9 name stays
  refused. Allowing it would claim a reading of rc.9's health code that nobody has
  recorded.
- **No new schema.** `chronos-observation/2` stays the format for harness-only
  properties. The other line put the same key into `/1`, and its rc.4 harness used
  it, so `/1` files with that key are still read and give the same bytes. Nothing
  new is written that way.

### 4. How the branches join

- One merge commit of the rc.9 branch into `claude/blissful-gates-63nq3i`. No rebase
  and no force-push, so both histories stay.
- The rc.9 branch is left as it is, because ComputeMesh draft PR
  Marioiubas/computemesh#32 names its commits.
- Chronos draft PRs #2 and #4 hold the same earlier commits. They stay open until the
  owner closes them.
- The sandbox branches are out of scope.

### 5. Documents (ADR-0059's G2 and G3)

- **Renumbering, as accepted.** The other line's ADR-0054 becomes ADR-0060 and its
  ADR-0055 becomes ADR-0061. Each says its old number, its branch, and what EXP-0062
  re-checked. 0056, 0057 and 0062 keep their numbers.
- **Where the old numbers must stay.** 36 scenario files name "ADR-0054" or
  "ADR-0055" in their descriptions, and predictions record those files'
  hashes. They are not edited. `rust/differential/README.md` says that inside
  `rc4/` to `rc9/` those numbers mean ADR-0060 and ADR-0061.
- **ADR-0053** was extended on both branches. This branch's text is kept, and the
  other line's reading for E1 is added as a marked section.

### 6. Steps

1. **U1, the baseline** (§2), committed on its own, before any merge.
2. **U2, the merge and the rule table**, with both lines' tests kept. A merge of
   the code without the table would not build, so they are one step.
3. **U3, the documents** (§5).
4. **U4, the record**: an experiment note with the baseline result, and the 14 pairs
   of EXP-0064 turned into tests.

Each step ends with `cargo test --release`, `clippy`, `fmt`, and Java
`verify`. The Java project and its fixtures are not touched.

## Not in this ADR

- **s1 to s6 on rc.9.** This is the main benefit, but it changes what is
  predicted. It needs a new name such as `computemesh-1.3.0-rc.9+m2`, a recorded
  reading of rc.9's health and endpoint code, and its own ADR.
- Any ComputeMesh change, new real runs, or an acceptance claim.
- The Windows concern (EXP-0061), which stays open.

## Alternatives

- **Two modules side by side, chosen by name.** This is the safest for the recorded
  predictions and the quickest. It keeps two copies of the scheduler, coordinator and
  worker, so every later fix is written twice. It is the fallback if U2 cannot
  meet the baseline.
- **Leave the branches apart.** No work now, but each new candidate widens the gap,
  and rc.9 never gets the service checks.
- **Rebuild rc.4 to rc.9 on this branch's model.** ADR-0059 §2 already rejects it: a
  third derivation of the same code.

## Consequences

- **Gains.** One place to fix a rule; the version table shows what
  each candidate changed; checks can be shared later.
- **Costs.** A large merge in 12 Rust files, and the rule table must be
  explained in the defence.
- **Risks.**
  - *The baseline sees only what the scenarios exercise.* They all have jitter 0 and
    loss 0, so a difference that needs either would be missed. U4 was to add
    comparisons with jitter and loss. U1 did it instead, while both old builds were at
    hand: the probes cover both, over 20 seeds.
  - *Run length.* This risk was real: U1 measured the difference, and it is now a row
    in the table.
  - *Health messages.* rc.4 to rc.9 do not send `ReplicaStatus` in the other line's
    model. If sending it changes a baseline output, that also becomes a row.
- **Undoing it.** Both parents stay on their branches, so reverting the merge restores
  today's state.

## Validation

The baseline of §2 is the test. The review that is still open for the rc.9 model
and harness applies to the unified model too; the baseline shows the predictions did
not change, not that they are right.

## Questions for the owner (answered)

1. **Approach.** One model with a rule table, rather than two modules side by side?
   Recommended: one model.
2. **Trace wording.** May the text of rc.4 to rc.9 service traces change, with their
   predictions and invariant reports unchanged? Recommended: yes. If no, both
   wordings are kept.
3. **Branch.** Merge into `claude/blissful-gates-63nq3i`? Recommended: yes.
4. **The other line's ADRs.** 0056, 0057 and the two renumbered ones say
   "proposed". Accept them on integration as the record of what was built?
   Recommended: yes, for the models only, since each says it authorizes nothing else.

## Relationships

- [ADR-0047](0047-computemesh-model.md) (the first model)
- [ADR-0052](0052-computemesh-real-system-differential.md) (the rules for predictions)
- [ADR-0053](0053-computemesh-1.3-differential-campaign.md) and
  [ADR-0054](0054-computemesh-rc3-model-revision-2.md) (this branch's rc.3 model)
- [ADR-0059](0059-computemesh-1.3.0-rc.9-campaign.md) (G1 to G3)
- [EXP-0062](../06-experiments/EXP-0062-computemesh-rc4-rc7-independent-check.md) and
  [EXP-0064](../06-experiments/EXP-0064-two-services-models-compared.md) (the evidence)

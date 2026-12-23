---
title: "ADR-0067 — i7 remembers cancels across a coordinator restart (computemesh-1.3.0+m2)"
type: adr
status: accepted
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# ADR-0067 — `i7` remembers cancels across a coordinator restart (`computemesh-1.3.0+m2`)

**Status: accepted 2026-12-23** by the owner, who was asked whether to correct `i7` in a new model version. Built.

## Context

`i7-no-requeue-after-cancel` says that a cancelled job is never assigned again. The check forgot every cancel when the
coordinator restarted, so a job restored as cancelled could be assigned again unseen
([EXP-0070](../06-experiments/EXP-0070-negative-controls.md)). That is a model error (kind 1 in
[ADR-0052](0052-computemesh-real-system-differential.md) §7). A name's rules never change once a prediction
names it, so the correction needs a new name.

## Decision

- **A new name**, `computemesh-1.3.0+m2`: model revision 2 of the released 1.3.0, with the same source pin.
- **One new rule**, `i7_across_restarts`. A job restored as cancelled counts as cancelled in the new incarnation.
  A cancel that never reached the disk does not, because ComputeMesh may then run the job on.
- **Every earlier name keeps the old `i7`**, and a test says so.
- **New scenarios for 1.3.0 should use the new name.** The 23 files of `rust/differential/1.3.0/` are not edited. Read them
  with `predict model=computemesh-1.3.0+m2`.

## Triage of past campaigns

The two forms of `i7` can differ only in a run where a job is cancelled and the coordinator then restarts.

| Looked at | Result |
|---|---|
| Scenario files under `rust/differential/` with a cancel and a later coordinator restart | one, `service-stop-not-saved` |
| The 23 predictions of EXP-0068, made again under the new name | the same but for the model's name; a test keeps it so |
| EXP-0069's 460 real runs, compared again with those predictions | the same rows for all 23 scenarios on both hosts: 8,350 verdicts per host, 4,090 agree, 30 reproduced |

No past verdict changes, and nothing was recorded again.

## Alternatives

- **Correct `i7` under every name.** No recorded output would change, but the names would no longer mean what they
  meant when the predictions were made.
- **Give rc.9 and 1.2.1 corrected names too.** No planned campaign uses them.

## Consequences

- There is one more version to list. Only one rule separates it from `computemesh-1.3.0`.
- `check` takes the version's rules instead of one flag.

## Validation

`cargo test --release`: the rule table, the controls under all eleven versions, `i7`'s behaviour per version, a cancel that
was never saved, and `the_corrected_i7_changes_no_prediction`.

## Relationships

Follows [ADR-0066](0066-shared-reliability-infrastructure.md) P1. Extends the version table of
[ADR-0063](0063-one-computemesh-services-model.md) and [ADR-0065](0065-computemesh-1.3.0-service-campaign.md).

## AI assistance

Written by Claude Code. The student should be able to explain why a correction that changes no result still gets a new name.

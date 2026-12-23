---
title: "ADR-0068 — s5 counts the report of a replica that ends in the tick it starts (computemesh-1.3.0+m3)"
type: adr
status: accepted
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# ADR-0068 — `s5` counts the report of a replica that ends in the tick it starts (`computemesh-1.3.0+m3`)

**Status: accepted 2026-12-23** by the owner, who was asked whether to correct `s5` in a new model version. Built.

## Context

`s5-health-kills` compares the health reports of each replica with those its probes should give. A replica always reports
once when it starts. If it also ended in that tick, the check expected this report but left it out of the ones it saw, so a
correct run failed. Generated schedules found this
([EXP-0072](../06-experiments/EXP-0072-generated-schedules.md)). It is a model error (kind 1 in
[ADR-0052](0052-computemesh-real-system-differential.md) §7), and as in [ADR-0067](0067-i7-across-restarts.md) the
correction needs a new name.

## Decision

- **A new name**, `computemesh-1.3.0+m3`: `+m2` with one more rule, `s5_counts_first_report`. The source pin is the same.
- **A start without its report still fails.** The correction counts the report; it does not skip the run.
- **Every earlier name keeps the old `s5`**, and a test says so.
- **New scenarios for 1.3.0 should use the new name.** No committed scenario, space or corpus entry is edited.

## Triage of past results

The old form can only fail a correct run. It never passes a wrong one that the new form fails.

| Looked at | Result |
|---|---|
| The four `full` samples of EXP-0072 for 1.3.0, 36,628 runs, explored again | 33 runs changed, each from an `s5` failure to none. Every trace is the same |
| The 23 predictions of EXP-0068, made again | the same but for the model's name; a test keeps it so |
| EXP-0069's 460 real runs, compared again | the same rows for all 23 scenarios on both hosts: 8,350 verdicts per host, 4,090 agree, 30 reproduced |
| Every committed prediction that has `s5` (59) | none has an `s5` failure |

## Alternatives

- **Skip `s5` for a run of no length.** Then a replica that never reports its start would pass.
- **Change `+m2`.** EXP-0072 already names it.

## Consequences

One more version to list. Only one rule separates it from `+m2`.

## Validation

`cargo test --release`: the rule table, the controls under all twelve versions, `s5` per version with and without the
report, and `the_corrected_checks_change_no_prediction`.

## AI assistance

Written by Claude Code. The student should be able to explain why the check compares two lists, and why leaving an
event out of one of them fails a correct run.

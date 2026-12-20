---
title: "2026-12-20 — D4: stale leases, publication, and a join-order control"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — D4: stale leases, publication, and a join-order control

## Intent

The owner said "Start D4". D4 is ADR-0052's campaign for stale leases and
artifact publication, including a coordinator restart. It also asks whether
D2's stale-partition discrepancy recurs.

## Changes and rationale

- **Campaign.** Ten runs each of `stale-partition` and `publish-restart` on the
  unchanged harness, `d32a620`.
- **Reading the code.** stale-partition disagreed again: 21 count verdicts in 7
  of 10 runs. Before calling it nondeterminism, I read both schedulers. They
  are the same: least loaded, ties to the lowest worker id. The model's
  workers join in order, while my harness started them all at once, so the
  worker behind the relay usually joined last and held one task instead of two.
- **Harness change, `3114ac3`.** This commit is on the draft pull request.
  Workers now join one at a time in the scenario's order, and the harness
  checks and records that order. This reproduces an initial condition that the
  scenario fixes. It does not adjust the system or the prediction.
- **Control.** Ten more stale-partition runs at `3114ac3`.
- **Records.**
  - [EXP-0050](../06-experiments/EXP-0050-computemesh-stale-leases-and-publication.md)
    has two data sets, `campaign/` and `control/`.
  - ADR-0052 has a new "D4 as run" section.
  - EXP-0048 gets a follow-up note. Its preliminary kind 3 reading becomes
    kind 2, and its tabled verdicts are unchanged.
  - The indexes, backlog, handoff and integration file are updated.

## Verification

- The harness is clean under `cargo fmt` and `clippy -D warnings`.
- **Campaign**, 14 min 41 s:
  - publish-restart: 120 agree, 0 discrepancies;
  - stale-partition: 89 agree, 21 discrepancies.
- **Control**, 552 s: stale-partition 110 agree, 0 discrepancies, with join
  order `n2, n3, n4` in all 10 runs.
- `verify-evidence` verified all 6 bundles.
- **Limits.** These are implementation tests on one host. They are not
  production observations.

## Problems and lessons

- **My D2 reading was wrong.** I had read the discrepancy as an
  under-specified prediction (kind 3). The cause was a condition my harness
  left to a race. Reading both sides' code was cheaper than more runs, and the
  control confirmed it.
- **D2 and D3 ran with racy joins.** Their records stand for their own
  revisions, and EXP-0050 says so.

## Next

D5: triage every discrepancy into §7's kinds and write a summary report. So
far every discrepancy is a harness error (i3 in D2, the join race here), and
no ComputeMesh defect has been found. H4 orphans are `reproduced`, and they
are ComputeMesh's documented behaviour. Q4 and Q5 of ADR-0052 are still the
owner's.

## AI assistance

Claude (an AI assistant) ran the campaign, read both schedulers, changed the
harness, ran the control, and drafted these records. The verdicts are
Chronos's `compare` output.

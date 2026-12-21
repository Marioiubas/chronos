---
title: "2026-12-20 — The ComputeMesh 1.3.0-rc.3 campaign on Linux (E5)"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — The ComputeMesh 1.3.0-rc.3 campaign on Linux (E5)

## Intent

Run ADR-0053's campaign: ten real runs of every scenario against ComputeMesh
1.3.0-rc.3 (`101532e`), compared with the `computemesh-1.3.0-rc.3` predictions.

## What was done

- **The harness.** It gained the seven service scenarios, `chronos-observation/2`
  and a CI matrix of 14 jobs with 90-day milestone retention. This is commit
  `9b1ad88` on draft pull request Marioiubas/computemesh#17; `src/` is unchanged.
- **The runs.** Ten runs of each scenario were made in this container and ten in
  GitHub CI. All 14 CI jobs and every other check passed. The 14 CI bundles verified
  against their `SHA256SUMS`.
- **The comparison.** Local and CI verdicts are identical, and every predicted outcome
  and predicted failure was observed. There are two discrepancies, both for E6:
  - the cancel/kill race expected by §4.1, in every run;
  - an s1 exercise-condition mismatch on the coordinator restart.

  The details are in
  [EXP-0057](../06-experiments/EXP-0057-computemesh-1.3-campaign.md).
- **`verify-evidence` accepts `chronos-differential/2`.** It had refused every `/2`
  report since E3, the committed EXP-0055 fixture bundle included. A test now covers
  this.

- **macOS, the same evening.** The owner's Mac was attached through Remote Control. The
  harness gained a `ps` process table where there is no `/proc` (ComputeMesh `ab4f82b`),
  and ran ten runs per scenario in two waves. Chronos was built and `compare` run on the
  Mac, and the data was pushed from there (`b4d6670`).
  - Every Linux verdict was reproduced.
  - Two results appeared only on macOS. One is s7 on stale-report, which a single run
    alone did not reproduce. The other is service-stop end timing.

## What went wrong

- **A container restart killed the local campaign partway through.** The four
  finished scenarios were kept. The other ten were started again from scratch, and
  nothing partial was used.
- **The first macOS aggregation passed two halves of one scenario in a single `compare`
  call.** It was refused, because the files share a name. Each half is now compared on its
  own.
- **The `verify-evidence` gap was a miss in E3.** Its tests compared `/2` files but
  never verified the resulting bundle.

## AI assistance

Claude Code wrote the harness changes, ran the campaign, fixed `verify-evidence` and
wrote the notes. The harness awaits the ComputeMesh maintainer's review, and nothing has
been independently verified.

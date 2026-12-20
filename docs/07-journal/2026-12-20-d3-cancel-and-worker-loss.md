---
title: "2026-12-20 — D3: cancellation and worker loss, ten runs each"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — D3: cancellation and worker loss, ten runs each

## Intent

The owner said "Start D3". D3 is ADR-0052's campaign for the cancellation and
worker-loss areas, and it adds the `SIGSTOP`/`SIGCONT` mapping that D2 left
out.

## Changes and rationale

- **Chronos, `f4793d9`.** Adds `rust/differential/worker-stop.json`. The model
  has no pause fault, so the freeze is modelled as a partition of the worker,
  and the file says how the two differ.
  - **Why not extend the model.** A pause fault would be a new model version
    and needs its own ADR.
  - **The stand-in first.** The cheaper question was whether the stand-in
    already predicts the counts.
- **ComputeMesh harness, `d32a620`.** This commit is on the draft pull request
  Marioiubas/computemesh#16. It adds `StopWorker` and `ContinueWorker`, and the
  `worker_stop` test. `src/` is still unchanged.
- **Records.**
  - [EXP-0049](../06-experiments/EXP-0049-computemesh-cancel-and-worker-loss.md)
    describes the campaign, and its data is in
    `docs/06-experiments/data/exp-0049/`.
  - ADR-0052 has a new "D3 as run" section.
  - The indexes, backlog, handoff and integration file are updated.

## Verification

- The harness is clean under `cargo fmt` and `clippy -D warnings`.
- The 30 runs took 16 min 42 s, and all passed.
- `compare` gave these results:

  | Scenario | agree | reproduced | discrepancy |
  |---|---|---|---|
  | cancel-running | 100 | 0 | 0 |
  | worker-kill | 110 | 10 (H4) | 0 |
  | worker-stop | 110 | 0 | 0 |

- `verify-evidence` verified all 6 bundles.
- **Limits.** These are implementation tests on one host. They are not
  production observations or performance figures.

## Problems and lessons

- **I corrected one sentence of my first draft of EXP-0049 before committing
  it.**
  - **What the draft said.** The runs with one overlapping task were possibly
    a 100 ms sampling artefact.
  - **What the data shows.** In those three runs, a frozen task had finished
    3.3 s before its rerun began, so the count is real.
- **Timing differs from the stand-in.** A frozen worker gives up on the
  coordinator only when it resumes, and its tasks run to their end unaware. So
  real overlap timing differs from the partition stand-in, although no count
  did.

## Next

D4 is the stale-lease and publication campaign, repeating stale-partition. It
decides whether D2's placement discrepancy recurs. D5 is triage. Q4 and Q5 of
ADR-0052 are still the owner's.

## AI assistance

Claude (an AI assistant) wrote the scenario, extended the harness, ran the
campaign, and drafted these records. The verdicts are Chronos's `compare`
output.

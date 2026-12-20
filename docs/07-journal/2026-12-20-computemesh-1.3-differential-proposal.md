---
title: "2026-12-20 — A proposal for a differential campaign against ComputeMesh 1.3.0-rc.3"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — A proposal for a differential campaign against ComputeMesh 1.3.0-rc.3

## Intent

The owner's independent review of ComputeMesh 1.3.0-rc.3 asked to "Coordinate
the Chronos differential campaign for cancellation, worker loss, stale leases,
service recovery and artifact publication." Chronos milestones need an ADR
first, so this session wrote
[ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md) as a
proposal, added two cheap first scenarios with a test, and stopped there.

## What was read

- **Chronos.** This repository at `cefb992`, the tip of the development branch
  (D5). The note that the branch was at `9457a61` on 2026-12-14 is out of
  date: 62 commits have landed since, including R3–R28, I1–I6 and D1–D5.
- **ComputeMesh, read-only.** The checkout of `rc/1.3` at `101532e`. These files
  were read: `docs/failure-semantics.md`, `services.md`, `platforms.md`,
  `protocol.md`, `json-output.md`, `src/scheduler.rs`, `src/service.rs` and
  `src/worker.rs`. The diff `v1.2.1..101532e` was read for batch-job changes,
  and none was found. `src/scheduler.rs` is identical at rc.2 and rc.3.
- **The harness.** Read-only: `claude/differential-harness` at `3114ac3`,
  the draft pull request Marioiubas/computemesh#16.

## Changes and rationale

- **ADR-0053, proposed.** It plans an rc.3 pin as a model of its own (E1), a
  harness port that reads `computemesh.cli/v1` and exit codes (E2), an
  exit-code property and a `not_modelled` verdict (E3), a services extension
  of the model (E4), the campaign (E5) and triage (E6). It adds triage kind 5,
  a gap between ComputeMesh's code and its documentation.
- **Two scenarios, on the existing `computemesh-1.2.1` model.**
  - `worker-loss-bound` predicts `1:F` in 20 of 20 runs.
  - `cancel-then-worker-kill` predicts `1:CCCCCC` in 20 of 20, with i7
    holding.
  - Both are batch scenarios, which the reading found unchanged.
- **A test** checks both predictions and their bundles. It fails when an
  expected status is changed.
- **A spot-check on a real binary.** One run of the checksummed `cmesh
  1.3.0-rc.2` binary on `127.0.0.1`. It is not a campaign run and not an EXP.
  - After a worker SIGKILL and a restart, the replica was started again, but
    `restarts` stayed 0.
  - A coordinator restart likewise left `restarts` unchanged.
  - Killing the replica itself raised it to 1.
  - This is recorded as D-1, a preliminary documentation divergence.
  - All processes were stopped afterwards, and the state stayed in the
    session's scratch directory.

## Verification

- `cargo fmt --check` and `cargo clippy --release --all-targets -- -D
  warnings` are clean.
- `cargo test --release` passes 630 unit tests, 1 of them new, and 82 parity
  tests.
- Java was not available on this host, so `java tools/Chronos.java verify`
  and `check-docs` were not run.
- No ComputeMesh branch, tag or ref was changed. Nothing was pushed except
  this branch.

## Next

The owner's answers to ADR-0053's questions. E1 starts only after that.

## Later the same day: accepted, and E1

The owner accepted ADR-0053. E1 pinned `computemesh-1.3.0-rc.3`. Reading the
diff `4108eea..101532e` in the seven files the model cites found no batch
change: every new branch in `scheduler.rs`, `worker.rs` and `coordinator.rs`
needs a service or a non-native isolation. So the pin is a name and a source
over the same rules, and a test shows all seven batch scenarios predict the
same bytes under both names once the pin is put back. A second test shows
`compare` refusing a 1.2.1 observation against an rc.3 prediction. No
committed output changed.

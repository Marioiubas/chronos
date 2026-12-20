---
title: "2026-12-20 — D2: a harness in ComputeMesh and its first real runs"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — D2: a harness in ComputeMesh and its first real runs

## Intent

The owner answered ADR-0052's first question: "Draft PR in ComputeMesh". I took
two further assumptions, both recorded in the ADR, and the owner can overturn
either:

- building and running ComputeMesh inside this container (Q2) was implied;
- `v1.2.1` is the target (Q3).

D2 is the harness and one smoke run per area.

## Changes and rationale

- **ComputeMesh, branch `claude/differential-harness`, `ecc1350`.** The branch
  adds `tests/differential/main.rs` and a README, proposed as the draft pull
  request Marioiubas/computemesh#16. This session watches the pull request and
  never merges it.
  - Four `#[ignore]` tests start separate `cmesh` processes and inject real
    faults: a cancel, a worker SIGKILL and restart, a silent relay, and a
    coordinator SIGKILL and restart.
  - They observe from outside only, and nothing in `src/` changes.
  - Each test writes a `chronos-observation/1` file.
- **Chronos.**
  - ADR-0052 now records the owner's answer and a "D2 as built" section.
  - [EXP-0048](../06-experiments/EXP-0048-computemesh-differential-smoke.md)
    holds the runs. Its data (predictions, observations, differential reports
    and manifests) is in `docs/06-experiments/data/exp-0048/`.
  - The backlog, the handoff, the integration file and both READMEs are
    updated.
- **Why outside observation.** Instrumenting `src/` would change the system
  under test, and it needs the owner's review. Properties the harness cannot
  see therefore read `not_observable`, and three properties are labelled as
  proxies or partial.

## Verification

- ComputeMesh `4108eea`, before any harness code: `cargo build --release` and
  `cargo test` passed.
- With the harness:
  - `cargo fmt --check` and `cargo clippy --release --all-targets -- -D
    warnings` are clean;
  - the default `cargo test --release --test differential` ignores all four
    tests;
  - the `--ignored` run passed in 137.65 s.
- `chronos compare` gave these results:
  - cancel-running: 10 agree;
  - worker-kill: 11 agree and 1 reproduced (H4, 2 orphans);
  - stale-partition: 8 agree and 3 discrepancies;
  - publish-restart: 12 agree.
- `verify-evidence` verified every bundle.
- **Limits.** These are implementation tests on one host, one run each. They
  are not production observations, and their counts are not performance
  figures.

## Problems and lessons

- **The first run's i3 "failures" were my error.** The first version of the i3
  proxy read `TaskView::attempts` as the latest assignment's number. That field
  counts completed attempts only, and ComputeMesh's scheduler numbers an
  assignment `attempts + losses + 1`. So i3 "failed" in three scenarios, and I
  traced it to the harness before reporting anything. This is ADR-0052 §7's
  kind 2, a harness error. The fix compares the recorded attempt with what the
  task processes themselves were told.
- **stale-partition differed between two runs.**
  - The exploratory run placed two tasks on the cut-off worker and agreed.
  - The recorded run placed one task there, which gave three discrepancies.
  - The model always places two. My preliminary reading is an under-specified
    prediction (kind 3), and D5 decides it with more runs.
- **Overlap lasted longer than modelled.** The partitioned worker killed its
  own tasks at its 20 s idle limit, so the overlap lasted about 8 s per task
  against the model's 7 ticks. That is a note for D3. It is not a verdict:
  tick measurements are refused in observations.

## Next

D3 is a repeated cancellation and worker-loss campaign, adding
SIGSTOP/SIGCONT. Q4 and Q5 of the ADR are still the owner's.

## AI assistance

Claude (an AI assistant) wrote the harness, ran it, and drafted this record.
The verdicts are Chronos's `compare` output. The triage is preliminary, and the
owner decides it.

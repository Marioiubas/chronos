---
title: "EXP-0054 — The differential harness on ComputeMesh 1.3.0-rc.3, reading computemesh.cli/v1 (ADR-0053 E2)"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0054 — The differential harness on ComputeMesh 1.3.0-rc.3 (ADR-0053 E2)

Milestone E2 of
[ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md): the
harness of ADR-0052 is ported to ComputeMesh 1.3.0-rc.3 (`101532e`). It reads
only documented outputs, and must "earn" the revision, as D2 earned `4108eea`.
This is the harness milestone, not the campaign: one run per scenario. The ten
runs per scenario, macOS, and triage are E5 and E6.

## Kind of evidence

- **Observations:** implementation tests of ComputeMesh on one Linux container,
  not production observations. Counts and times are not performance figures.
- **Predictions:** simulated results of `computemesh-1.3.0-rc.3` (20 seeds each,
  [EXP-0053](EXP-0053-computemesh-1.3-rc3-pin.md)).
- `101532e` is a campaign research pin, not an acceptance or release pin.

## Where it is

- **ComputeMesh:** branch `claude/differential-harness-1.3`, draft pull request
  Marioiubas/computemesh#17 (base `rc/1.3` only so the diff shows the harness).
  The branch starts at `101532e`, and `src/` is unchanged.
  Harness commit **`5e241f1`**.
- **Chronos:** the scenario files `rust/differential/1.3.0-rc.3/*.json`. These are
  the 1.2.1 files with only `model` changed, and a test holds them to that. The
  harness carries their digests.

## What the port changed

| Topic | 1.2.1 harness (#16) | 1.3.0-rc.3 harness (#17) |
|---|---|---|
| Observation channel | the library client (`computemesh::client`) | `cmesh status, submit, job, cancel, wait --json` with schema `computemesh.cli/v1` (any other schema is refused); exit codes; `cmesh fetch` |
| Recorded attempt (i3 proxy, h2) | `TaskView.last.attempt` | the `INDEX ATTEMPT` line each task prints, read from `stdout_tail` |
| i3 | every finished task | only tasks with a recorded result (`exit_code` not null) |
| i4 | partial: the leases of recorded results | **not observable**: `cli/v1` leaves leases out |
| Scenarios | 5 | 7: adds `cancel-then-worker-kill` and `worker-loss-bound` |
| Volatile records | — | per fault, the task processes alive just before it; per run, `wait --json` exit code and state, `cancel --json` exit code, task fields |

Two harness errors were found and fixed before the clean run, both kind 2 of
ADR-0052 §7:

- **`--json` placed after `--`.** It became part of the task's command, so every
  test failed at once.
- **i3 counted a task that never exited.** A task failed by the loss bound has no
  result, so there is nothing to fence. The 1.2.1 harness had the same latent
  error, but no 1.2.1 scenario reached the loss bound. The first run's i3
  `discrepancy` on `worker-loss-bound` is kept in
  [first-run/](data/exp-0054/first-run/).

## Results (harness `5e241f1`, clean; one run per scenario)

**Commands** (2026-12-20, Linux 6.18 container, rustc 1.97.0): in the
ComputeMesh worktree,

```sh
cargo build --release --locked --all-targets
CHRONOS_OBSERVATION_DIR=… cargo test --release --locked --test differential -- --ignored --test-threads 1
```

This gave 7 passed, in 386 s. Then, in Chronos,
`chronos predict rust/differential/1.3.0-rc.3/NAME.json DIR` and
`chronos compare PREDICTION OBSERVATION DIR`.

Every observation names system revision `101532e…` and harness revision
`5e241f1…`.

| Scenario | Outcome | `wait --json` | agree | reproduced | discrepancy | not_observable | not_exercised |
|---|---|---|---|---|---|---|---|
| cancel-running | `1:CCCCCC` | exit 2, cancelled | 9 | 0 | 0 | 10 | 3 |
| cancel-then-worker-kill | `1:CCCCCC` | exit 2, cancelled | 8 | 0 | **2** | 10 | 2 |
| publish-restart | `1:SSSSSS` | exit 0, succeeded | 11 | 0 | 0 | 9 | 2 |
| stale-partition | `1:SSSS` | exit 0, succeeded | 10 | 0 | 0 | 9 | 3 |
| worker-kill | `1:SSSSSSSSSSSS` | exit 0, succeeded | 10 | 1 (h4) | 0 | 9 | 2 |
| worker-loss-bound | `1:F` | exit 2, failed | 8 | 1 (h4) | 0 | 10 | 3 |
| worker-stop | `1:SSSSSS` | exit 0, succeeded | 10 | 0 | 0 | 9 | 3 |

The raw files are in [data/exp-0054/](data/exp-0054/): observations,
predictions, differentials and evidence manifests. The coordinator and worker
logs are not committed, because they print tokens.

**What the runs show:**

- **cancel-then-worker-kill: two discrepancies.** h4 passed and 0 runs were
  orphaned, against 2 predicted. The run records 4 live task processes before the
  cancel and **0 before the worker kill** one tick later. The abort reached the
  worker first, so nothing was left to orphan.
  - ADR-0053 §4.1 expected this race.
  - **Candidate triage: kind 3, an under-specified prediction.** The model lands
    the crash before the abort. This is not a defect.
  - i7, the point of the scenario, agreed.
  - The race is the same in both runs; E6 decides the triage.
- **worker-loss-bound** behaves as documented:
  - five runs, all orphaned (h4 reproduced);
  - `attempts` stays 0, since losses use no attempt;
  - `1:F`, and `wait` exits 2.
- **Cancelled and failed jobs make `wait --json` exit 2,** as json-output.md
  documents for 1.3. Chronos does not compare exit codes until E3.

## CI

- **The `differential` job** runs on #17 on every push (Linux). Its bundle is
  kept 30 days.
- **`test (macos-latest)` failed on #17,** in the `src/` unit test
  `worker::tests::workspaces_are_private_and_broker_files_never_outlive_them`
  (`EINVAL` from `make_workspace`).
  - It fails the same way on `101532e` itself.
  - It passes at `98e8036` and `0ed3df1`, where `src/worker.rs` is unchanged.
  - **Not this PR's.** It looks intermittent on macOS. One comment was posted on
    the PR and the job was re-run once.
  - The branch cannot carry a fix, because `src/` must stay at the pin.
- **The re-run passed;** all 9 checks on `5e241f1` are green.
- **The CI bundle was checked here (2026-12-20).** It is artifact
  `differential-50625521381-1`, 33 930 bytes, and expires 2027-01-19 (30 days).
  - Every line of its `SHA256SUMS` verified.
  - `environment.json` names system `101532e` and harness `5e241f1`, on
    `Linux 7.0.0-1024-azure x86_64`.
  - Its 7 observations were compared here with the rc.3 predictions. The verdict
    counts are the same as the local run's, scenario by scenario, including the
    2 discrepancies on cancel-then-worker-kill.
  - The bundle is not committed; it stays on GitHub until it expires.

## Limitations

- One run per scenario on the local Linux host, and one in Linux CI. macOS was not run: no macOS host is
  available to this session.
- i4 is now not observable; i3 and i6 stay proxies or partial.
- The harness was written and run by the agent. Its review is the ComputeMesh
  maintainer's; independent verification is CodeProof's or a reviewer's.

## Next

E3: `chronos-observation/1` gains the `exit-code` property and harness-only
properties with the verdict `not_modelled`.

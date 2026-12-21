---
title: "2026-12-21 — A declared sweep for the cancel/kill race (ADR-0055)"
type: journal
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# 2026-12-21 — A declared sweep for the cancel/kill race (ADR-0055)

## Intent

Close E6-1, an under-specified prediction, as ADR-0052 §7 asks. The sweep is
widened, and the widening is recorded with its reason. A guard scenario keeps
what the widening gives up.

## What was done

- **ADR-0055 drafted** (`4d108ff`), from a scratch check: moving only the kill
  from tick 61 to 62 turns h4 from fails to holds, in 20 of 20 seeds. Jitter
  cannot do this, because in the model it only adds delay.
- **Accepted** on "Build ADR-0055", with all three questions answered by the
  draft.
- **Built at Chronos `395645d`:**
  - `chronos-sweep/1` and `predict ... sweep=FILE`;
  - the optional swept record in `chronos-prediction/1`;
  - the sweep file for `cancel-then-worker-kill`;
  - the guard scenario;
  - two tests.
- **ComputeMesh draft PR #17:**
  - **`9be5d75`:** the guard `cancel_then_late_worker_kill` in the harness, with
    `Differential-Runs: 10` and `Differential-Milestone: true`;
  - **`b5794ea`:** `rc/1.3`'s fix to `tests/windows.rs`, ported because
    `windows-build` went red.

  `src/` is unchanged at the pin.
- **[EXP-0060](../06-experiments/EXP-0060-computemesh-cancel-kill-sweep.md):**
  - the swept prediction is h4 `varies` (20 pass, 20 fail);
  - the 30 E5 observations compare with 0 discrepancies, and exactly 60
    verdicts change;
  - the guard agrees in 10 local and 10 CI runs (CI run 50861313839, artifacts
    until 2027-03-21);
  - 10 new CI runs of the race also agree.

## Checks run

- **Rust:** `cargo test --release` passes (670 unit and 82 parity tests);
  `cargo clippy --release --all-targets` reports nothing; `cargo fmt` was
  applied. Rust 1.97.0.
- **`predict` reproducibility:** at `395645d` it reproduces the committed m1
  prediction E5 used (`data/exp-0054/predictions/`) byte for byte.
- **Comparisons:** every `compare` exits 0. The CI bundles' `SHA256SUMS` verify.
- **Java:** `java tools/Chronos.java verify` prints "PASS: complete JDK-only
  verification", and `check-docs` passes (261 files, 2660 links). OpenJDK
  25.0.5.1.
- **Evidence:** `chronos verify-evidence` verifies the 9 manifests in
  `data/exp-0060`.

## The 10-run CI campaign on `9be5d75`

Run 50861313839 (`Differential-Runs: 10`, `Differential-Milestone: true`)
completed with `success`. Artifacts are kept until 2027-03-21. Each differential
job and its conclusion:

cancel_running success, cancel_then_late_worker_kill success, cancel_then_worker_kill success, publish_restart success, replica_coordinator_restart success, replica_crash success, replica_crash_loop success, replica_stale_report success, replica_unhealthy success, replica_worker_kill success, service_stop success, stale_partition success, worker_kill success, worker_loss_bound success, worker_stop success.

On that commit, the 22 other checks passed and `windows-build` failed. The PR's
head, `b5794ea`, is green: 23 of 23 checks, after one re-run of `windows-build`.

## What went wrong

- **`windows-build` on #17 is red.** The cause is ComputeMesh's own
  `health_check_processes_do_not_outlive_their_check`. That test was also red at
  the pin, and it is intermittent across commits.
- **The ported test fix did not cure it.** On `b5794ea` a grandchild was still
  alive 2 s after the check exited.
- **Left for the owner.** It is reported on #17. `windows-build` was re-run once
  on `b5794ea`, and it passed, which leaves the head green (23 of 23). Fixing the
  intermittent failure may need ComputeMesh `src/`, which this campaign keeps at
  the pin.
- **The local guard run started before the harness commit.** The commit changed
  no file during the run, and the observation names the commit that holds the
  tree that ran.

## AI assistance

Claude (Anthropic) drafted and built ADR-0055, wrote the harness entry, ran the
real runs and comparisons, and wrote this record. The owner's decision was the
message "Build ADR-0055". No review or signoff was written by an agent.

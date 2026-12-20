---
title: "EXP-0057 — The ComputeMesh 1.3.0-rc.3 differential campaign: ten runs of every scenario on Linux (ADR-0053 E5)"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0057 — The ComputeMesh 1.3.0-rc.3 campaign on Linux (ADR-0053 E5)

Milestone E5 of
[ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md): ten real
runs of every scenario of §4.1–§4.5 against ComputeMesh 1.3.0-rc.3 (`101532e`). Each
scenario ran on two Linux hosts, this cloud container and GitHub's CI runner, and each run
was compared with `computemesh-1.3.0-rc.3`'s predictions. Triage is E6. This note
records the verdicts; it does not classify them.

ADR-0053 asked for "one EXP note per area pair". The fourteen scenarios ran as one
campaign, at one harness revision, on the same two hosts, so one note records them all,
area by area.

## Kind of evidence

- **Observations:** implementation tests of ComputeMesh on two Linux hosts. They are not
  production observations. Counts and times are not performance figures.
- **Predictions:** simulated results of the `computemesh-1.3.0-rc.3` model (20 seeds
  each). They are the files committed with
  [EXP-0054](EXP-0054-computemesh-1.3-harness.md) (batch) and
  [EXP-0056](EXP-0056-computemesh-1.3-services-model.md) (services). `predict` at
  Chronos `bef4bec` rebuilt all fourteen byte for byte before the campaign.
- `101532e` is a campaign research pin. It is not an acceptance pin, a release pin or
  an Alpha 001 pin, and none of those was touched.
- Nothing here was reported by an earlier agent: every run below was executed in this
  milestone, on 2026-12-20.

## What was built for E5

**ComputeMesh**, branch `claude/differential-harness-1.3`, draft pull request
Marioiubas/computemesh#17. Harness commit **`9b1ad88`**; `src/` is still `101532e`.
Changed files:

- `tests/differential/main.rs`:
  - the seven service scenarios of §4.4, run with `cmesh service run/stop/list --json`;
  - s1, s2, s3, s5, s6/i7 and s8 judged from 250 ms samples of `job --json`, and
    `service list` every fourth sample;
  - h3 and h4 kept from the batch harness;
  - the harness-only property `s7-exec-check-tree` (CHANGELOG 1.3.0 CM13-01);
  - `chronos-observation/2`, with `exit_codes` and `harness_only`, for every scenario.
- `tests/differential/README.md`: the service scenarios, the property table, the
  exec-check mechanism and the CI matrix.
- `tests/differential/ci-bundle.sh`: `environment.json` records the test name and
  retention.
- `.github/workflows/differential.yml`: one job per scenario (14), `fail-fast: false`.
  The run count and retention come from the commit trailers `Differential-Runs` (1–20)
  and `Differential-Milestone`, or from `workflow_dispatch` inputs. Retention is 90 days
  for a milestone run and 30 otherwise.

**One harness deviation from ADR-0053 §4.4.** The health check is an exec check, not the
tcp check the ADR sketched. A `fail-INDEX` file in the markers directory makes it fail.
The exec form is what CM13-01 is about, and it lets s5 time its failures exactly. The tcp
form is not exercised.

**Chronos, this commit:**

- `verify-evidence` now accepts `chronos-differential/2` reports. Since E3, `compare`
  has written `/2` for `/2` observations, but `verify-evidence` still required `/1`.
  Every bundle of this campaign, and the committed
  [EXP-0055](EXP-0055-computemesh-exit-code-not-modelled.md) `fixture-v2` bundle, failed
  with "is not a chronos-differential/1 report".
- The fix:
  - the `differential-report` kind names either version (`src/evidence/verify.rs`);
  - `compare_writes_a_bundle_that_verifies_and_exits_1_on_a_discrepancy` now also
    compares the `/2` fixture and verifies its bundle. It failed before the fix and
    passes after.
- No report changed, and no prediction or fixture was edited.

## Commands

**Local** (cloud container, Linux 6.18, rustc 1.97.0, 4 CPUs). In the ComputeMesh
worktree at `9b1ad88`, with a clean tree, `cargo test --release --test differential --
--ignored --test-threads 1 --exact NAME` ran with `CHRONOS_RUNS=10`, in three parallel
groups of scenarios.

- A container restart at about 14:35Z killed the campaign. By then four scenarios had
  finished: `replica_stale_report`, `replica_worker_kill`, `worker_loss_bound` and
  `stale_partition`.
- The other ten were started again from scratch at 14:36Z.
- Nothing from the interrupted scenarios is used. Their partial log directories were
  left out, and each scenario's observation file is written only once all its ten runs
  are done.
- Every scenario ended `1 passed`. Times ranged from 204 s (`cancel_running`) to 1 750 s
  (`replica_stale_report`).

**CI** (GitHub Actions, `ubuntu-latest`, Linux 7.0.0-1024-azure, rustc 1.100.1): workflow
run 50634140837 on `9b1ad88`, triggered by the push with `Differential-Runs: 10` and
`Differential-Milestone: true`.

- All 14 differential jobs passed, as did every other check on the head: `test` on
  Ubuntu and macOS, `broker` on Ubuntu and macOS, `audit`, `msrv`, `windows-build` and
  `broker-acceptance-script`.
- The 14 bundles were downloaded through the REST API, and every line of their
  `SHA256SUMS` verified.
- Every `environment.json` names system `101532e`, harness `9b1ad88`,
  `runs_per_scenario: 10`, `retention_days: 90` and `test_exit_status: 0`.
- The artifacts expire 2027-03-20.

**Chronos**, at this commit, for each observation:

```sh
chronos compare PREDICTION OBSERVED DIFF_DIR
chronos verify-evidence DIFF_DIR      # 14 of 14 verified, local and CI
```

## Results

Every observation names system revision `101532e` and harness revision `9b1ad88`.

**Local and CI gave the same verdicts.** The per-scenario summaries and the
property-by-verdict counts are identical: `diff` of the two CSVs, without the source
column, is empty. Every measurement had a single value across the ten runs of a scenario,
on both hosts. Only times differ.

The verdict counts below are for each host, ten runs each.

| Area | Scenario | Outcome (×10) | `wait` exit | agree | reproduced | discrepancy | not_observable | not_exercised | not_modelled |
|---|---|---|---|---|---|---|---|---|---|
| 4.1 cancellation | cancel-running | `1:CCCCCC` | 2 | 100 | 0 | 0 | 100 | 30 | 0 |
| 4.1 cancellation | cancel-then-worker-kill | `1:CCCCCC` | 2 | 90 | 0 | **20** | 100 | 20 | 0 |
| 4.2 worker loss | worker-kill | `1:SSSSSSSSSSSS` | 0 | 110 | 10 (h4) | 0 | 90 | 20 | 0 |
| 4.2 worker loss | worker-stop | `1:SSSSSS` | 0 | 110 | 0 | 0 | 90 | 30 | 0 |
| 4.2 worker loss | worker-loss-bound | `1:F` | 2 | 90 | 10 (h4) | 0 | 100 | 30 | 0 |
| 4.3 stale leases | stale-partition | `1:SSSS` | 0 | 110 | 0 | 0 | 90 | 30 | 0 |
| 4.3 stale leases | replica-stale-report | `1:RR` | — | 140 | 10 (s8) | 0 | 140 | 50 | 10 |
| 4.4 services | replica-crash | `1:RR` | — | 150 | 0 | 0 | 150 | 40 | 0 |
| 4.4 services | replica-crash-loop | `1:P` | — | 150 | 0 | 0 | 150 | 40 | 0 |
| 4.4 services | replica-unhealthy | `1:R` | — | 170 | 0 | 0 | 140 | 40 | 10 |
| 4.4 services | replica-worker-kill | `1:RR` | — | 130 | 20 (h4, s8) | 0 | 150 | 40 | 0 |
| 4.4 services | replica-coordinator-restart | `1:RR` | — | 130 | 10 (s8) | **10** | 150 | 40 | 0 |
| 4.4 services | service-stop | `1:CC` | 2 | 190 | 0 | 0 | 130 | 30 | 10 |
| 4.5 publication | publish-restart | `1:SSSSSS` | 0 | 120 | 0 | 0 | 90 | 20 | 0 |

In the `wait` exit column, "—" means a service still running at the horizon. `wait` was
not called and its exit code is null; `compare` gives that `not_observable`, as the
prediction of an unfinished job requires.

**Every predicted outcome was observed in all 20 of 20 real runs.** That covers the 10 local
and 10 CI runs of each of the 14 scenarios, 280 runs in all. The exit-code property agreed
wherever `wait` was called.

**Every failure the model predicted was reproduced in every run:**

- **h4, orphaned processes:** on worker-kill, worker-loss-bound and replica-worker-kill.
  On Unix the worker's children outlive a SIGKILL, as documented.
- **s8, the restart count:** on replica-worker-kill, replica-coordinator-restart and
  replica-stale-report. The counts:
  - after a worker kill, `restarts` reports 0 where 1 replica was restarted;
  - after a coordinator restart, 0 where 2 were restarted;
  - after the partition, 8 where 9 were restarted.

  This is D-1 as the model reads rc.3: losses and replicas ended by a coordinator's death
  are not counted.

**The harness-only property `s7-exec-check-tree` passed** in every run where it was
exercised: 10 of 10 on replica-unhealthy, replica-stale-report and service-stop, on both
hosts. Every check process's child was gone within 2 s of the check's exit. Its verdict is
`not_modelled`, as E3 defined, and no harness-only failure was counted.

**Service timing (s2, s5) passed on both hosts in every run.** Under the 30 s
`max-backoff`, the crash loop's gaps between runs were:

- local run 1: 1.87, 3.22, 7.00, 10.7, 18.3, 33.3, 33.2 and 33.2 s;
- CI run 1: 1.90, 3.24, 7.04, 10.8, 18.2, 33.2, 33.2 and 33.2 s.

`restart_backoff` gives 1, 2, 4, 8, 16, 30, 30 and 30 s. Every gap lies between that
value and the value plus 3.75 s of housekeeping and 1.5 s of polling. These are
measurements on shared machines, not performance figures.

### The 30 discrepancy rows (per host), for E6

1. **cancel-then-worker-kill: h4 and `orphaned_runs`, in each of the 10 runs (20 rows).**
   - The model predicts that the kill lands before the abort, so 2 runs are orphaned and
     h4 fails, in 20 of 20 seeds.
   - Every real run records 4 live task processes before the cancel, and 0 before the
     worker kill one tick (250 ms) later. The abort had already ended them, so h4 passed
     and nothing was orphaned.
   - ADR-0053 §4.1 expected this race, and EXP-0054 saw it in one run. It now holds in 20
     of 20 real runs.
   - i7, the cancel's finality, agreed everywhere.
   - Candidate kind 3, an under-specified prediction. The prediction is not changed.
2. **replica-coordinator-restart: s1, in each of the 10 runs (10 rows).** The prediction
   says s1 is `not_exercised` (20 of 20 seeds); the harness says `pass`.
   - **The model:** `service_check.rs` exercises s1 only on a replica's `Completed` or
     `Lost` note. When the coordinator dies, the worker kills its replicas, they are
     placed again after recovery, and no such note is written.
   - **The harness:** it judges s1 from its samples whenever it has any.
   - **The real system** broke none of s1's rules: there were no S or F statuses, no C
     before the stop, and no replica pending too long. So this disagreement is about when
     s1 counts as exercised, not about whether it held.
   - Candidate kind 1 or 2, a harness or model error in the exercise condition. It is not
     a ComputeMesh defect. Nothing is changed before E6.

No other discrepancy and no harness-only failure was found.

## Where it is

[data/exp-0057/](data/exp-0057/), with `ci/` and `local/` each holding:

- `observations/`: the 14 `chronos-observation/2` files, 10 runs each;
- `differentials/`: the reports, CSVs and evidence manifests from `compare`;
- `summary.csv`, `discrepancies.csv` and `property-verdicts.csv`, tallied from the
  reports with a scratch script that is not committed.

`ci/bundles/NAME/` keeps each CI bundle's `environment.json` and `SHA256SUMS`. The full
bundles stay on GitHub until they expire. The coordinator and worker logs are not
committed, because they print tokens.

## Limitations

- **macOS was not run.** ADR-0053 named "this host" as macOS, but no macOS host is
  available to this session. E5 is therefore complete on Linux only. A macOS campaign
  needs the owner's machine.
- **Both hosts are Linux,** one kernel each. Ten runs per host is evidence, not proof:
  the race in finding 1 could go the other way on a slower or more loaded machine.
- **i1–i6, i8–i11 and s4 are `not_observable` through `computemesh.cli/v1`,** as in E2.
  i3 and i6 stay proxies or partial.
- **The local runs ran three scenarios at a time on 4 CPUs.** That load is not
  representative of anything, and timings are not performance figures.
- **The harness and this note were written by the agent.** Reviewing the harness falls
  to the ComputeMesh maintainer. Independent verification falls to CodeProof or another
  independent reviewer. Neither has happened.

## Next

E6: triage the two findings above by ADR-0052 §7, with the owner's review. Two items carry
over from earlier milestones:

- the unexplained wrapper-kill observation of the spot-check;
- the macOS-only `src/` unit-test failure at `101532e`.

Regression contracts are drafted only for kind 4, and none is a candidate yet.

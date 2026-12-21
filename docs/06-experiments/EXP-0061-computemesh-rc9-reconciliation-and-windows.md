---
title: "EXP-0061 — D-1 and D-2 against rc.9, and the intermittent Windows health-check failure"
type: experiment
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# EXP-0061 — D-1 and D-2 against rc.9, and the intermittent Windows health-check failure

This note answers two of the owner's decisions of 2026-12-21:

- "D-1/D-2: Reconcile against rc.9's current implementation and documented
  restart semantics."
- "Windows intermittent failure: Investigate independently. A passing rerun
  does not establish that process cleanup is correct. Keep this as an open
  acceptance concern."

It is a **reading and a record**. No ComputeMesh process ran for this note, and
no Chronos prediction was made. Every count below comes from the ComputeMesh
sources at the named commits, or from GitHub Actions job records read through
the REST API on 2026-12-21. The plan to extend the campaign to rc.9 is
[ADR-0059](../05-decisions/0059-computemesh-1.3.0-rc.9-campaign.md).

## Part 1 — D-1 and D-2 against rc.9

### What D-1 and D-2 were

Both were documentation divergences (kind 5), seen on rc.3
([EXP-0052](EXP-0052-computemesh-1.3-preliminary-findings.md)):

- **D-1.** services.md said RESTARTS counts every restart. On rc.3, a restart
  after a lost worker or after a coordinator restart left `restarts` unchanged.
- **D-2.** A replica's clean exit (code 0) counted in `attempts`, but
  json-output.md called `attempts` "Failed attempts so far".

### The revisions read

| Candidate | Commit | Relevant change |
|---|---|---|
| rc.3 | `101532e` | the campaign pin; D-1 and D-2 observed here |
| rc.4 | `98e8036` | `97c4198`: `restarts` = `attempts` + `losses` (D-1), and docs say `attempts` counts every exit (D-2) |
| rc.5 | `e7f6d2e` | CM13-04: a start is held until its record commits |
| rc.6 | `fb74e2c` | CM13-05: a worker lost before the `Assign` was sent counts nothing |
| rc.7 | `aceac04` | CM13-06: an attempt whose process never started counts nothing |
| rc.8 | `6e7f32d` | docs only: when restarts are counted (F-2, F-3) |
| rc.9 | `e4a7c96` | docs only: the allowance is per replica (F-4, F-5); equals `rc/1.3` on 2026-12-21 |

`git diff aceac04 e4a7c96 -- src` touches only `src/cli_json.rs` and
`src/protocol.rs`. Removing comment lines (`///`) leaves no changed line. So
**rc.9's behaviour is rc.7's**, and rc.8 and rc.9 change only the documented
contract.

### rc.9's implementation

In `src/scheduler.rs` at `e4a7c96`:

- **The total** (line 301–304). A service's `restarts` is the sum over its
  replicas of `attempts + losses`.
- **Exits** (line 1565). `attempts += 1` when a replica's result arrives. Since
  rc.7, an attempt the worker reports as never started does not count.
- **Lost workers** (line 1095). `losses += 1` when a replica's worker is lost.
- **Coordinator restarts** (lines 1799–1802). A coordinator restart that finds
  a replica `running` adds one loss.

So each of the three events counts once, **when the restart becomes due**, not
when the next start happens.

### rc.9's documentation

- **services.md and json-output.md (`restarts`).** A restart is counted when it
  becomes due: at an exit, a lost worker or a coordinator restart. An attempt
  whose process never started is not counted. The value is summed per replica.
- **json-output.md (`attempts`).** For service replicas: "exits so far,
  whatever the exit code; an attempt whose process never started is not
  counted (1.3.0-rc.7 and later workers)". Losses are not counted here.
- **failure-semantics.md, "The bound".** For each replica with *k* lost
  dispatches (a coordinator crash or a lost worker between the commit and the
  process start):
  - in general, `starts − 1 ≤ restarts ≤ starts + k`;
  - while the latest start still runs, or if the service was stopped while it
    ran, `restarts ≤ starts − 1 + k`;
  - the extra one appears only while a restart is due but not yet started. It
    stays if the service is stopped in that gap.
  - The service's value is the sum, so the allowances add up across replicas.

### Reconciliation

- **D-1 is resolved on rc.9, by reading.** Lost workers and coordinator restarts
  are counted, and the documentation names all three causes. What rc.9 adds is a
  documented *upper* allowance, which is new contract and not a divergence:
  - one per replica waiting to start again;
  - *k* per lost dispatch;
  - with workers older than rc.7, one per attempt that never started.
- **D-2 is resolved on rc.9, by reading.** `attempts` counts exits whatever the
  exit code, minus attempts that never started, and the documentation says so.
- **Neither was a defect.** Both remain historical findings on rc.3. The rc.3
  pins (`computemesh-1.3.0-rc.3`, and `+m2` from ADR-0054) and their
  predictions are unchanged, and s8 still reproduces D-1 there.
- **What a Chronos model of rc.9 must change.** The earlier sessions' rc.7
  model (ADR-0057 on `proposed/computemesh-1.3.0-rc.5-differential`) checks
  `starts − 1 ≤ restarts ≤ starts − 1 + k` (`s3b-restart-bound`). rc.9
  documents a looser bound while a restart is due but not yet started. A
  scenario observed in that gap, or stopped in it, would be a false discrepancy
  under `s3b`. ADR-0059 proposes the two-level bound as a new check, with the
  replica's state at observation as its input.

### Limitations

- **This is a reading, not a run.** That rc.9's code matches its documentation
  in every path is ADR-0059's campaign to test, not this note's claim.
- **The prior-agent work is not verified here.** The rc.4–rc.7 models, their
  harness branches, and their reported 39–44 macOS runs per candidate were
  produced by other sessions. Only one thing about them was run in this
  session: `cargo test --release` on that branch at `0192178`. It passed: 655
  unit tests (1 ignored) and 82 parity tests, with rustc 1.97.0 on Linux. That
  their predictions match real rc.4–rc.7 runs is reported by them, not checked
  here.

## Part 2 — the intermittent Windows failure

### The test and the claim it checks

`tests/windows.rs`, `health_check_processes_do_not_outlive_their_check`, is
ComputeMesh's own test of CM13-01 on Windows. An exec health check runs in its
own Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (`src/service.rs`,
`run_check`). Dropping the guard closes the job's only handle, and the kernel
then ends the check's whole tree. The test has two cases:

1. **Check exits.** A check starts a grandchild that rewrites `hb-check-exited`
   every 200 ms. It sleeps 4 s, writes the marker `check-exited`, and exits 0.
   The test:
   - waits for the marker;
   - deletes the heartbeat file, retrying while it is held;
   - sleeps 2 s;
   - fails with "grandchild processes survived" if the file is back.
2. **Service stopped.** A check runs for 300 s and is cancelled. The test
   waits for the job to finish, then makes the same check on
   `hb-service-stopped`.

### What was collected

The collection covered every `windows-build` job of every `CI` run that
ComputeMesh's Actions API returned on 2026-12-21: 94 runs, 96 jobs, 5 of them
cancelled.

- **What is committed.** For each job:
  - run, attempt, commit, branch, conclusion and start time;
  - the SHA-256 (first 8 hex digits) of the `tests/windows.rs` at that commit;
  - for failures, the failing test and the panic location and message, read
    from the job log.
- **Where.** [`data/exp-0061/windows-build-jobs.tsv`](data/exp-0061/windows-build-jobs.tsv).
- **What is not committed.** The raw job logs.

### Observations

| `tests/windows.rs` | Used by | Jobs | Passed | Failed | How they failed |
|---|---|---|---|---|---|
| `afc6619b` | rc.3 pin `101532e`, rc.4 bump `98e8036`, PR #17 up to `9be5d75` | 11 | 8 | 3 | 2 × `health check longer than 1024 bytes` (line 405, the submit); 1 × survived (`9be5d75`) |
| `d4a0b5e2` | `317c510` (first fix) | 1 | 0 | 1 | survived |
| `64649923` | `0ed3df1` (rc.4) through `e4a7c96` (rc.9), harness branches rc.4–rc.7, PR #17 `b5794ea` | 29 | 26 | 3 | survived: `59ac7b0`, `44563c3`, `b5794ea` |

On the current test file (`64649923`, unchanged from rc.4 to rc.9), the test
failed 3 times in 29. Each failure was the same: case 1,
`hb-check-exited`, at `tests\windows.rs:219` ("grandchild processes survived").
Case 2 never failed. `src/service.rs` (`run_check`) and `src/winjob.rs`
are identical from rc.4 to rc.9 (`git diff 0ed3df1 e4a7c96 -- src/service.rs
src/winjob.rs` is empty). `TreeGuard` in `src/worker.rs` is unchanged too: that
file's changes are CM13-06's `started` flag. The harness and fix branches in the
table may carry other `src/` changes, but none of these three.

The pin's file failed in two other ways:

- **The submit was refused.** The check's encoded command passed the
  1024-byte limit, so the job was never created. Whether that happens depends
  on the runner's temporary path. `317c510` fixed it by putting scripts in
  files.
- **An early assertion.** The pin's version asserted the tree dead while the
  check was still sleeping, so the grandchild was legitimately alive.
  `0ed3df1` fixed it with the `check-exited` marker.

### Two explanations, not yet separated

- **A. The assertion is too early (a test timing fault).** The marker is
  written *before* the check exits. After it, several steps must still happen:
  - PowerShell must shut down;
  - the worker's `child.wait()` must return;
  - the guard must drop and close the job;
  - the kernel must end the grandchild.

  The test allows about the deletion time plus 2 s for all of this. A
  PowerShell exit that takes longer than that on a loaded runner would leave
  the heartbeat writing after the deletion. Then the file reappears although
  cleanup is correct, only later.
- **B. Cleanup is sometimes wrong (an implementation defect).** The job stays
  open, or the grandchild is not in it. Reading the code found no path for
  either:
  - the job handle is unnamed and not inheritable, so the worker holds the
    only handle;
  - no breakaway limit is set, so descendants cannot leave the job;
  - the child is assigned while suspended;
  - the guard is never disarmed in `run_check`.

  But reading is not evidence of absence.

The record cannot separate A from B. Under both, the heartbeat is still being
written 2 s after the marker. Under A it stops a little later; under B it never
stops. **No run so far measured that.** The failures cluster in case 1, where
the deadline starts before the event it waits for. That fits A. It does not
exclude B.

### The diagnostic (run 2026-12-21, authorized under ADR-0059)

**The branch.** Draft pull request Marioiubas/computemesh#30, branch
`claude/windows-health-check-diagnostic`, from rc.9 `e4a7c96`. It changes only
`tests/windows.rs` and the `windows-build` step of `ci.yml`, and is not for
merging.

**What it adds.**
- **`f4b02b9`: an ignored test, `diag_health_check_tree_end_latency`.** It
  runs 30 checks that start a grandchild and exit. For each it prints a `DIAG`
  line:
  - when the check's PowerShell process ended, in ms after the check's marker
    was seen;
  - when the grandchild ended, the same way;
  - `IsProcessInJob` for the grandchild.

  A grandchild alive 60 s after its marker fails it. The Windows job runs the
  Windows tests a second time with this test included, under the same load.
- **`d991ef1`: the original test, instrumented.** When it would fail, it first
  keeps deleting the heartbeat every 100 ms. It takes the writer as gone once
  the file has not come back for 3 s (a live writer rewrites it every 200 ms),
  prints how long the writer was last seen, and then fails as before.

**Runs.**
- `f4b02b9`: run 1.
- `d991ef1`: run 1, then 11 re-runs of `windows-build` alone, stopped at 12
  jobs. That is 13 Windows jobs in all.
- Evidence:
  [`data/exp-0061/diagnostic-jobs.tsv`](data/exp-0061/diagnostic-jobs.tsv) and
  [`data/exp-0061/diagnostic-diag-lines.txt`](data/exp-0061/diagnostic-diag-lines.txt).
  The job logs are not committed.

**Observations.**

| Measure | Result |
|---|---|
| Diagnostic trials (12 jobs at `d991ef1` × 30) | 360 |
| Grandchild in a job | 360 of 360 |
| Grandchild alive 60 s after the marker | 0 |
| Grandchild ending more than 2 s after the marker | 0 |
| Grandchild end after the marker, max / mean | 55 ms / 6 ms |
| Original test runs at `d991ef1` (2 per job) | 24, of which 1 failed (job 12, attempt 12, first step) |
| That failure's `DIAG survived` line | `writer_last_seen_ms_after_2s_check=0 writer_stopped=true` |

The `f4b02b9` run added 30 more trials, all with the grandchild in a job and
ending within 46 ms. Its two original-test runs passed.

**Reading the one captured failure.**
- The heartbeat file existed at the test's 2 s check.
- Deleted once more, it never came back during the next 3 s, although a live
  writer rewrites it every 200 ms.
- So no grandchild was writing at the moment of failure. The file was one
  final write that landed after the test had deleted it, before the tree was
  ended.

The test fails then for a process that is already dead.

### Conclusion, and what stays open

- **The evidence supports explanation A** (a test timing fault) **and found no
  evidence for B** (a cleanup fault):
  - every grandchild measured was in the check's Job Object;
  - every one ended within 55 ms of the marker;
  - the one real failure caught was a stale file, not a live process.
- **Why it fails at times.** The test deletes the heartbeat before it knows the
  tree has ended, then treats any file present 2 s later as survival. One
  write in flight across the deletion is enough to fail it.
- **A test fix, for the maintainer to choose:**
  - judge survival by rewrites over a window, as the diagnostic does, rather
    than by one existence check;
  - or delete only after the heartbeat has stopped changing.

  ComputeMesh `src/` needs no change on this evidence, and this note proposes
  no change to it.
- **Limits.**
  - The runs used GitHub's `windows-latest` runners only: 390 trials and 26
    runs of the original test.
  - Finite runs cannot prove that cleanup never fails.
  - The trials ran in the same process as the other Windows tests, but most
    after the suite's busiest seconds.
- **Status.** This is still recorded as an **open acceptance concern** until
  the owner or the maintainer decides. The evidence now points to the test,
  not to process cleanup.

## Reproducibility record

- **Who ran it:** this session (container, Linux), 2026-12-21.
- **Sources read:** ComputeMesh `rc/1.3` at `e4a7c96` and the candidate refs
  above, fetched from `origin`.
- **Job records:** `gh api repos/Marioiubas/computemesh/actions/runs?per_page=100&page=1..3`,
  then for each run and attempt `.../runs/ID/attempts/A/jobs`, then
  `.../jobs/ID/logs` for failures.
- **Prior-agent stack:** `cargo test --release` in `rust/` at Chronos
  `0192178`, run in a separate worktree, as described in Part 1.

## Run history

- 2026-12-21: first record (this note).
- 2026-12-21: the diagnostic on draft PR #30 (`f4b02b9`, `d991ef1`): 390 trials clean, 1 of 26 original-test runs failed on a stale file with no live writer.

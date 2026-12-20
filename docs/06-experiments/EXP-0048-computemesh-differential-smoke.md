---
title: "EXP-0048 — Does real ComputeMesh 1.2.1 behave as the Chronos model predicts in one smoke run per area?"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0048 — Does real ComputeMesh 1.2.1 behave as the Chronos model predicts in one smoke run per area?

This is milestone D2 of
[ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md). It
uses four scenarios, one for each area: cancellation, worker loss, stale
leases, and artifact publication. Each scenario was run **once** against real,
separate `cmesh` processes built from ComputeMesh `v1.2.1`. The real faults
were these:

- `cancel` from an admin client;
- `SIGKILL` of a worker process, then its restart;
- a TCP relay that goes silent without closing any socket;
- `SIGKILL` of the coordinator process, then its restart.

Chronos's `compare` then checked each observation against the model's
20-seed prediction.

The evidence has two sides, and they are kept apart:

- **The observations are implementation tests of ComputeMesh on one Linux
  container.** They are not production observations, and their counts are not
  performance figures.
- **The predictions are simulated results** of the Chronos model (ADR-0047).

One run per scenario is a smoke test. It is not a campaign, and nothing here is
a general claim about ComputeMesh.

## Question and hypothesis

1. **Do the harness's fault mappings do what they claim?** These are the D2
   checks of ADR-0052's Validation section.
   - SIGKILL of a worker leaves its task processes alive.
   - The relay holds both sockets open while it forwards nothing, long enough
     for the coordinator to evict the worker.
   - The coordinator comes back on its state directory.

   *Counterexample:* no orphan, a closed socket, or a lost job.
2. **Does each observed outcome, property and count fall inside what the
   model predicted?** *Counterexample:* a `discrepancy` verdict.

## Method and controls

- **ComputeMesh.** Revision `4108eea9b005a4f7e371ad1a6b31079a436375e6`
  (`v1.2.1`), cloned with push access to a scratch directory. Before any harness
  code existed:
  - `cargo build --release` passed;
  - `cargo test` passed (212 + 5 + 22 + 37 + 3 tests, and 0 in one target).
- **The harness.** `tests/differential/` on branch
  `claude/differential-harness`, commit `ecc1350`. It is proposed as the draft
  pull request Marioiubas/computemesh#16, and an agent never merges it. It
  changes nothing in `src/`. It records the pinned revision only when `src/`,
  `Cargo.toml` and `Cargo.lock` equal it.
  - It starts `cmesh coordinator` and `cmesh worker` as separate processes,
    with default timings: a 3 s heartbeat and a 15 s eviction.
  - Its time mapping is 1 tick = 250 ms of wall-clock time, counted from the
    moment every worker is connected.
  - It observes from outside only:
    - the admin client's views;
    - the outputs `transfer::fetch_job` returns (what `cmesh fetch` downloads);
    - a `pid-INDEX-ATTEMPT-PID` file each task writes;
    - the process table, sampled every 100 ms.
  - How it decides each property is in its `tests/differential/README.md`.
    Three properties are proxies or partial: i3, i4 and i6.
- **The command.**
  `cargo test --release --test differential -- --ignored --test-threads 1`
  with `CHRONOS_OBSERVATION_DIR` set. It finished in 137.65 s.
- **Chronos.** `rust/target/release/chronos` built from `d682ed2` with a clean
  tree. It ran `predict differential/NAME.json DIR` (20 seeds) and
  `compare PREDICTION OBSERVATION DIR` for each scenario. `verify-evidence`
  verified every bundle.
- **Control.** Each observation carries its scenario's SHA-256 and the pinned
  revision. `compare` refuses a file where either differs (D1's tests).

## Reproducibility record

- **Chronos source.** Branch `claude/blissful-gates-63nq3i`. The binary is
  from `d682ed2`. The data is committed with this record.
- **Harness.** ComputeMesh branch `claude/differential-harness` at
  `ecc13501282f66f6a771e21d9a4fc21266c021c0`.
- **Toolchain and host.** Rust 1.97.0 on Linux 6.18.44 x86_64, executed
  2026-12-20. Every process ran as one OS user.
- **Data.** [`data/exp-0048/`](data/exp-0048/) holds, for each scenario:
  - the prediction and its manifest;
  - the observation, as the harness wrote it;
  - the differential report (JSON and CSV) and its manifest.

  Each observation's `volatile` part holds its wall-clock details: when each
  task process was seen alive, how late each fault was injected (at most
  2 ms), and the epochs. Chronos does not compare it.
- **Not bit-reproducible.** A real run records what happened. It has no seed
  that replays it.

## Observations

**The fault mappings did what they claim.**

- **Worker kill.** Two task processes of the killed worker `n3` were alive
  500 ms after its `SIGKILL`.
- **Partition.** In the first, exploratory run, the coordinator's log shows
  `heartbeat timeout, dropping worker` for `n2`, and its two tasks requeued.
  Meanwhile the worker's log shows no closed connection until its own 20 s
  idle limit: `coordinator silent for 20s, reconnecting`. It then shows a TLS
  handshake that timed out against the silent relay, and a new session after
  the heal.
- **Restart.** The coordinator came back with epoch 2 after epoch 1.

**Verdicts** (`compare`; the table counts one observed run per scenario):

| Scenario | Outcome | agree | reproduced | discrepancy | not_observable | not_exercised |
|---|---|---|---|---|---|---|
| cancel-running | `1:CCCCCC` (predicted 20/20) | 10 | 0 | 0 | 9 | 3 |
| worker-kill | `1:SSSSSSSSSSSS` (20/20) | 11 | 1 (h4) | 0 | 8 | 2 |
| stale-partition | `1:SSSS` (20/20) | 8 | 0 | **3** | 8 | 3 |
| publish-restart | `1:SSSSSS` (20/20) | 12 | 0 | 0 | 8 | 2 |

**Counts observed, with the predicted range in brackets:**

| Scenario | runs_started | tasks_run | reruns | overlapping_tasks | orphaned_runs | restarts |
|---|---|---|---|---|---|---|
| cancel-running | 4 [4] | 4 [4] | 0 [0] | 0 [0] | 0 [0] | 0 [0] |
| worker-kill | 14 [13–14] | 12 [12] | 2 [1–2] | 2 [0–2] | 2 [1–2] | 0 [0] |
| stale-partition | **5** [6] | 4 [4] | **1** [2] | **1** [2] | 0 [0] | 0 [0] |
| publish-restart | 9 [7–12] | 6 [6] | 3 [1–6] | 0 [0] | 0 [0] | 1 [1] |

**Facts seen, not judged.** These facts are not properties of the formats,
so no verdict covers them.

- **The partitioned worker kills its own tasks.** It gave up on the silent
  coordinator after its 20 s idle limit and killed its running tasks. Its
  stale tasks therefore never reported. They were seen alive until about
  27 s, and the reruns elsewhere had started at about 18.7 s.
- **Attempt numbers can repeat.** After the coordinator restart, three
  requeued tasks ran again under the same `CMESH_ATTEMPT` number, 1. The
  number counts completed attempts and losses. The restart apparently
  restored neither for a task that was running; the source was not read for
  this. Leases still differed (i4 passed).
- **Overlap lasted longer than modelled.** The overlap lengths differ from the
  model's. The model predicts 14 ticks of overlap in total, 7 per task. The
  first run saw about 8.3 s per task, about 33 ticks. Tick measurements are
  refused in observations (D1), so this is a note for D3, not a verdict.

## Triage (preliminary; D5 decides)

These readings follow the kinds of ADR-0052 §7.

- **stale-partition: runs_started, reruns and overlapping_tasks.** In this run
  the scheduler placed one of the four tasks on the cut-off worker `n2`. In the
  first, exploratory run it placed two, and the counts were 6, 2 and 2, inside
  the prediction. The model places two in every seed. The likely kind is **3,
  an under-specified prediction**: a seed-only sweep does not vary which
  worker the real scheduler picks first. Nothing is widened yet. D5 decides
  this with more runs. A prediction is never widened just to absorb a
  discrepancy.
- **The i3 proxy in the first, exploratory run.** Kind **2, a harness
  error**, fixed before the committed run.
  - **What happened.** The first version compared the recorded attempt with
    `TaskView::attempts`. That field counts completed attempts only, while an
    assignment's number also counts losses (ComputeMesh's
    `src/scheduler.rs:1312`). So i3 "failed" in three scenarios.
  - **The fix.** The harness now compares the recorded attempt with the highest
    attempt number any of the task's processes ran under.
  - **What is claimed.** Nothing about ComputeMesh.
- **worker-kill: h4 `reproduced`.** This is not a defect by itself. ComputeMesh
  documents orphans on Unix (`docs/failure-semantics.md`). Whether to change
  that is the owner's decision.

## Analysis and limitations

- **Question 1: supported** for the three mappings used.
  - `SIGSTOP`/`SIGCONT` belongs to none of these four scenarios and was not
    run.
  - The partition was a user-space relay, not a network fault in the kernel.
- **Question 2: supported for three scenarios in one run each, not for
  stale-partition.** The two finds:
  - The model's H4 prediction, task processes outliving a killed worker, is
    reproduced on the real code.
  - The model's placement is narrower than the real scheduler's.
- **Not observable from outside**, so these read `not_observable`:
  - i1, i2, i5, i8, i9, i10 and i11;
  - h1, and `results_lost_to_restarts`.
- **Proxies and partial checks.** i3 is a proxy. i4 and i6 are partial.
- **Setup.** One host, one OS user, one run per scenario. Task lengths are
  spread over each scenario's range by index, not drawn as the model draws
  them. The worker warned that its tasks could read the coordinator's
  credentials. That is a property of this test setup, not of a recommended
  deployment.

## Run history

- **2026-12-20, exploratory.** The harness had uncommitted changes
  (`+uncommitted` in its revision). Cancel-running ran first, then the other
  three.
  - All outcomes matched.
  - i3 "failed" three times: the harness error above.
  - stale-partition placed two tasks on `n2`, and all its counts agreed.
  - These files are not committed. The logs were kept in a scratch directory.
- **2026-12-20, this record.** Harness `ecc1350`, clean. All four scenarios ran
  in one command. Results as tabled.
- **2026-12-20, follow-up from D4 (not a re-run of this record).** The
  stale-partition discrepancy above is now explained.
  [EXP-0050](EXP-0050-computemesh-stale-leases-and-publication.md) traced it to
  the order in which workers join.
  - Both schedulers break placement ties by the lowest worker id, and ids
    follow join order.
  - This harness started all workers at once.
  - With ordered joins (harness `3114ac3`), ten control runs agreed on every
    count.

  The preliminary kind 3 reading above gives way to kind 2, a harness error.
  D5 records the triage. The verdicts tabled here stay as observed.

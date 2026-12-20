---
title: "EXP-0044 — The ComputeMesh 1.2.1 model: do its invariants hold under faults, and which hypotheses fail in the model?"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0044 — The ComputeMesh 1.2.1 model: do its invariants hold under faults, and which hypotheses fail in the model?

Everything here is a **simulated result** about a **model**: the reading of ComputeMesh 1.2.1's source
(`computemesh@4108eea`, v1.2.1) that [ADR-0047](../05-decisions/0047-computemesh-model.md) puts into Chronos's
simulator. Time is logical ticks of 250 ms of *simulated* time. Nothing here was measured on hardware, and nothing here
is a finding about ComputeMesh itself until it is reproduced against the real code.

## Question and hypothesis

1. **Do the eleven invariants of ADR-0047 hold** in the model under partitions, coordinator crashes, power losses,
   failed storage batches, worker process crashes, and message loss with cancels?
   *Counterexample:* any invariant violation in any run.
2. **Which of the hypotheses H1–H4 fail in the model, and under which faults?** Expected from the source as read:
   - H2 and H3 can fail after a power loss with `synchronous=NORMAL` and never with `FULL`;
   - H1, H2, and H3 can fail after a storage batch fails;
   - H4 fails whenever a worker's process crashes with tasks running.
   *Counterexample:* a hypothesis failing under `FULL` sync with no failed batch, or H4 holding after such a crash.
3. **Does a partition run a task twice at once,** and for how long?

## Method and controls

- **Model.** `rust/src/computemesh/` as committed with this record:
  - one coordinator (n1) and three workers (n2–n4) with 2 slots each;
  - latency 1 tick and commit delay 1 tick;
  - a checkpoint every 8 transactions;
  - tasks of 20–60 ticks unless stated.
- **Families**, each on seeds 1–20 (160 runs):
  - `partition`: 6 tasks; n2 is cut off at tick 40 and healed at 240.
  - `partition-spare`: 4 tasks of 200–300 ticks, so other workers have free slots when n2's session is evicted;
    jitter 2.
  - `coordinator-crash`: 12 then 4 tasks; n1's process crashes at 70 and restarts at 100.
  - `power-normal` and `power-full`: 12, 4, and 2 tasks; n1's host loses power at 110 and is back at 140. The two
    differ only in `sync`.
  - `batch-fail`: 15 % of storage batches fail (`batch_fail` 150 per mille); n1 crashes at 400 and restarts at 420.
  - `worker-crash`: 12 tasks; n3's worker process crashes at 30 and restarts at 50.
  - `lossy-cancel`: jitter 3 and 10 % loss; 20 % of task runs fail (`max_attempts` 2); job 1 is cancelled at 40 and
    job 2 submitted at 41; n1 crashes at 300 and restarts at 330.
- **Horizon and budget.** Each run's horizon is 1 200 ticks (1 500 for `lossy-cancel`), with an event budget of
  5 000 000.
- **Randomness.** SplitMix64 keyed streams seeded from the run's seed (ADR-0007).
- **Checks.** `check.rs` reads only the trace's notes and the fault list.

## Reproducibility record

- **Source:** branch `claude/blissful-gates-63nq3i`, the I3 commit on top of `857490c`; the measurement was taken on
  that tree before the commit.
- **Toolchain:** Rust 1.97.0 (std only) on Linux 6.18.44 x86_64, executed 2026-12-20.
- **Command:**

  ```sh
  cd rust && cargo test --release --lib exp_0044_sweep -- --ignored --nocapture
  ```

  This prints the table below. The scenario texts are in that test in `rust/src/computemesh/tests.rs`.
- **Cross-check through the command line.** The same 160 runs were also written as `chronos-scenario/1` files and run
  through `chronos scenario FILE DIR`, with a scratch script that is not committed. The results:
  - every run exited 0;
  - `chronos verify-evidence` accepted every bundle;
  - the counts matched the table.
- **Example files** are in [`rust/scenarios/`](../../rust/scenarios/):
  - `computemesh-partition.json`;
  - `computemesh-power-normal.json`;
  - `computemesh-worker-crash.json`.

## Observations

| family | runs | invariant violations | H1 | H2 | H3 | H4 | reruns (mean) | runs with overlap | longest overlap (ticks) | orphaned runs |
|---|---|---|---|---|---|---|---|---|---|---|
| partition | 20 | 0 | 0 | 0 | 0 | 0 | 1.45 | 0 | 0 | 0 |
| partition-spare | 20 | 0 | 0 | 0 | 0 | 0 | 1.55 | 19 | 21 | 0 |
| coordinator-crash | 20 | 0 | 0 | 0 | 0 | 0 | 6.05 | 0 | 0 | 0 |
| power-normal | 20 | 0 | 0 | 15 | 7 | 0 | 6.10 | 0 | 0 | 0 |
| power-full | 20 | 0 | 0 | 0 | 0 | 0 | 4.00 | 0 | 0 | 0 |
| batch-fail | 20 | 0 | 14 | 17 | 13 | 0 | 2.20 | 0 | 0 | 0 |
| worker-crash | 20 | 0 | 0 | 0 | 0 | 20 | 1.95 | 17 | 28 | 37 |
| lossy-cancel | 20 | 0 | 0 | 0 | 0 | 0 | 1.35 | 0 | 0 | 0 |

The H columns count runs in which that hypothesis had at least one violation.

**Examples of the messages:**

- **power-normal, seed 3.** `durable job 1 was SSSSSSSSSSSS and is restored as SSSSSSSPPPPP (a power loss took 4
  committed transactions)`. Also: `job:1 pins 2 outputs of task 1/7`.
- **batch-fail, seed 3.** `job 1 is flagged durable as SSSSSSSSSSSS while the disk holds SSSSSSSPSSSS`. After the
  restart, the same job's comparison is reported under H3 with `(1 batches failed to commit before)`.
- **worker-crash, seed 2.** `task 1/1 keeps running as an orphan until t=46 after its worker's process crashed`.

**Unit tests.** 17 tests cover the model:

- 8 port ComputeMesh's own scheduler tests, reduced to one slot per task;
- 3 cover the connection and the disk;
- 6 cover whole runs and the reader's refusals.

The ComputeMesh `scenario` bundle has its own test. `cargo test --release` gives 580 unit and 82 parity tests.

## Analysis and limitations

**Question 1.** No invariant failed in 160 runs.

During development, one apparent i9 failure appeared in the batch-fail family. It came from a durable flag set over a
result whose own batch had failed. ComputeMesh's `FinishMarks` documents that case ("unless its own batch failed,
which is logged"). It is therefore not a promise of the code, and ADR-0047 now reports it under H3. A second apparent
H1 failure on cancels was a checker error and has been fixed. A cancel stores no task rows, and H1 now reads the disk as
a restore would.

**Question 2.** The expected pattern held:

- **Power loss.** H2 and H3 failed only under `synchronous=NORMAL` (15 and 7 of 20 runs) and never under `FULL`.
- **Failed batches.** They produce H1, H2, and H3 failures.
- **Worker process crash.** H4 failed in all 20 runs, with 37 orphaned runs.

In the model, a power loss under NORMAL can roll back acknowledged results. A task then runs again and its output is
pinned twice (H2). This follows from three things read in the source:

1. SQLite WAL with NORMAL may lose the last commits on power loss.
2. `persist_and_publish` publishes even when a batch fails.
3. Reconciliation drops `job:` pins only for missing jobs.

These are claims about the model. Each points at code worth testing for real: a power-cut test with NORMAL sync, and a
SIGKILL of a worker process with running tasks.

**Question 3.** With every slot busy, or tasks shorter than the eviction delay, a partition caused reruns but no
overlap (`partition`). With free slots elsewhere (`partition-spare`), 19 of 20 runs ran a task twice at once, for up to
21 ticks (5.25 s of simulated time).

The window comes from the timeouts read in the source. The coordinator evicts a silent session after 15 s, checked
every 3.75 s, and reassigns at once. The partitioned worker kills its tasks only after 20 s without inbound traffic,
checked at each 3 s heartbeat. The lease fence (i3) keeps the late results out, and that is what the model shows.

**Threats to validity:**

- **Model fidelity.** The model is a reading of the source, not the code:
  - every task takes one slot;
  - memory, GPUs, tags, dependencies, client retries, tokens, TLS, and job garbage collection are not modeled;
  - sessions are an abstraction of TCP;
  - process deaths are modeled as EOFs and refusals.
- **Fixed parameters.** The fault times and workloads are fixed, so the sweep explores seeds, not fault schedules.
  That exploration is I5.
- **Finite runs.** 160 finite seeded runs are evidence, not proof.
- **Self-review.** The checker and the model were written by the same author (an AI assistant) and have not been
  independently reviewed.

## Run history

- **2026-12-20.** I3 tree on top of `857490c`, Rust 1.97.0, Linux. Result: 160 runs, no invariant violations, and the
  hypotheses as tabled. Exploratory runs before the H1 and i9 corrections are not part of this record. Their outcomes
  are described above.

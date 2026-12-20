---
title: "2026-12-20 — I3: a ComputeMesh 1.2.1 model with its invariants and hypotheses"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — I3: a ComputeMesh 1.2.1 model with its invariants and hypotheses

## Intent

The owner asked: "Start I3". I3 is the third IntelligenceOS milestone of
[ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md). It puts a
model of ComputeMesh 1.2.1's coordination into Chronos's simulator, so that its
invariants can be checked under faults. The model is read from
[the protocol note](../02-architecture/computemesh-1.2.1-protocol.md) and from
the source at `4108eea`.

The decision is [ADR-0047](../05-decisions/0047-computemesh-model.md), written
before the code. The evidence is
[EXP-0044](../06-experiments/EXP-0044-computemesh-model.md).

## Changes and rationale

- **`rust/src/computemesh/`** (new module):
  - `scheduler.rs` ports ComputeMesh's scheduler, reduced to one slot per task:
    - placement;
    - completion behind the lease fence;
    - worker loss, requeued at the front, with failure after 5 losses;
    - cancel with aborts;
    - restore.
  - `disk.rs` models `state.db`:
    - committed transactions with a synced prefix;
    - `synchronous=NORMAL`, which syncs at each checkpoint, or `FULL`, which
      syncs every commit;
    - a power loss that keeps a drawn prefix of the unsynced commits.
  - `connection.rs` stands for TCP: ordered frames, immediate acks,
    go-back-N retransmission, and resets.
  - `coordinator.rs` models:
    - the epoch bump, restore, and reconciliation;
    - the persister's group commit, with batches retried one by one when
      the group fails;
    - acknowledgments after commit;
    - publication to the artifact hub;
    - eviction and pings.
  - `worker.rs` models:
    - connect with backoff;
    - heartbeats with the idle check;
    - tasks of drawn length;
    - orphans after a process crash.
  - `check.rs` rebuilds holders, leases, durability, and pins from the trace's
    notes alone. It reports:
    - 11 invariants;
    - hypotheses H1–H4;
    - measurements.
  - `scenario.rs` reads the ComputeMesh form of `chronos-scenario/1` and runs
    it.
- **`scenario/file.rs`:** `Scenario::parse` dispatches on `model`. The Raft
  reader now points a ComputeMesh file to it.
- **`scenario/report.rs`:** checks carry a `kind`. The report can add
  `model_source` and `measurements`.
  - Only invariants decide the verdict.
  - Raft reports keep their exact bytes.
- **`app/scenario_run.rs`:** a ComputeMesh bundle has no run file. It prints a
  hypotheses line, and the exit status ignores hypotheses.
- **`evidence/verify.rs`:** the verdict check counts only non-hypothesis
  violations.
- **`trace_json.rs`:** now generic over the protocol.
- **Examples:** three ComputeMesh scenario files in `rust/scenarios/`.

## Corrections made during the work

Two apparent failures turned out to be errors in the checker or in the
reading. Both were corrected before the recorded sweep.

- **H1 on cancels.** A cancel stores no task rows, so the disk showed `P` where
  memory showed `C`. A restore would rebuild `C`. H1 now reads the disk as a
  restore would.
- **i9 after failed batches.** A job was flagged durable over a result whose own
  batch had failed. ComputeMesh's `FinishMarks` documents this case: "unless its
  own batch failed, which is logged". i9 therefore excludes restarts after a
  failed batch or a lost commit, and those comparisons are reported under H3,
  with the cause.

## Verification

- **`cargo fmt`; `cargo clippy --release --all-targets`:** no warnings.
- **`cargo test --release`:** 580 unit tests and 82 parity tests pass. The new
  tests are:
  - 17 for the model;
  - 1 for the scenario reader;
  - 1 for the ComputeMesh bundle.

  The I2 Raft scenario tests are unchanged and pass.
- **EXP-0044's sweep:** 8 families on seeds 1–20, 160 runs, with no invariant
  violation. The hypotheses failed as tabled there. The same 160 runs through
  `chronos scenario` all exited 0, and `verify-evidence` accepted every bundle.
- **`java rust/tests/jdk/ParitySweep.java rust/target/release/chronos`:**
  `checks=87 failures=0`.
- **`java tools/Chronos.java verify`:** passes. It ran 788 tests, the
  architecture rules, and 218 Markdown files with 2,346 local links, and checked
  the packaged demos against their fixtures (Temurin JDK 25, Linux).

## Limitations

- The model is a reading of the source, not ComputeMesh's code. Every result
  is a simulated result about the model.
- Model simplifications:
  - one slot per task;
  - no memory, GPUs, tags, dependencies, client retries, tokens, TLS, or job
    garbage collection;
  - TCP abstracted.
- A hypothesis failing in the model is a reason to test the real code. The
  tests worth doing are:
  - a power cut with NORMAL sync;
  - a SIGKILL of a worker process with running tasks.

  Neither is a finding about ComputeMesh. Nothing here was measured on
  hardware.
- The fault schedules are fixed. Exploring and minimizing them is I5.
- The model and the checker were written by an AI assistant (Claude) and have
  not been independently reviewed.
- Hosted CI is still blocked by the account's billing. Every check ran in this
  container.

## Next

I4: CodeProof acceptance reports (schema 1.0.0, `observed`, unsealed) and
regression contracts from saved counterexamples, with its own ADR first.

---
title: "EXP-0046 — Does bounded exploration find the models' known failures, and does minimization shrink them while they still fail?"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0046 — Does bounded exploration find the models' known failures, and does minimization shrink them while they still fail?

This record tests the commands and the benchmark suite of
[ADR-0049](../05-decisions/0049-fault-exploration-and-minimization.md). Every
number here is a **simulated result**: Chronos's educational Raft and its
ComputeMesh 1.2.1 model, in logical time, over finite seed ranges. Nothing was
measured on hardware, no wall time is recorded, and a space that finds nothing
is evidence for its seeds and schedules only, not a proof.

## Question and hypothesis

1. **Does `explore` find the known failures** where earlier records found them:
   EXP-0042's leadership lost with `persist=later` (and with torn writes), and
   EXP-0044's hypotheses under a coordinator power loss with `sync=normal`, and
   the orphaned task after a busy worker's crash?
   *Counterexample:* a positive cell with no found run.
2. **Do the control cells find nothing:** `persist=first`, lossy PreVote
   elections, `sync=full`, and the ComputeMesh invariants under faults?
   *Counterexample:* any found run in a control cell.
3. **Is the suite reproducible:** does exploring again give the committed
   tables and kept scenarios, byte for byte after the provenance line?
4. **Does `minimize` give a smaller scenario that still fails its target**, with
   the same seed, the same result twice, and bundles that `verify-evidence`
   accepts?
5. **Can a minimized failure become a regression contract** (ADR-0048) at once?

## Method and controls

- **Chronos:** `rust/target/release/chronos` built from `5ed71c4` with a clean
  tree (the code and ADR-0049; `tree=clean` in every table's provenance line).
- **The suite** (`rust/benchmarks/*.json`, `chronos-space/1`):

  | Space | Axis | Seeds | Target | Runs | Role |
  |---|---|---|---|---|---|
  | `raft-power-loss` | `persist`: first, later, later-torn (`disk=8`), on `power-loss-election`, jitter 1 | 1–100 | invariants | 300 | positive, `first` a control |
  | `raft-prevote-loss` | `loss`: 0, 50, 150, on `raft-prevote`, jitter 2, five nodes | 1–50 | invariants | 150 | control |
  | `computemesh-power-sync` | `sync`: normal, full, on EXP-0044's coordinator power loss | 1–20 | hypotheses | 40 | positive, `full` a control |
  | `computemesh-worker-crash` | `schedule`: none, crash-busy, power-loss-busy, crash-idle | 1–10 | `check:h4-no-orphans` | 40 | positive and controls |
  | `computemesh-invariants` | `schedule`: partition, coordinator crash, coordinator power loss, worker then coordinator; `sync=full`, jitter 2, loss 50 | 1–10 | invariants | 40 | control |

- **`chronos explore rust/benchmarks/NAME.json rust/benchmarks/results/NAME`**
  for each space; the results were committed in `f68bf0f`.
- **`chronos minimize FILE DIR`**, twice into two directories, for each kept
  scenario in the results: `raft-power-loss-r101` (later), `-r201` (later-torn),
  `computemesh-worker-crash-r11`, and `computemesh-power-sync-r01`. The target
  was chosen by the command: the first failing invariant, else hypothesis.
- **`chronos contract`** with `expect=detected checks=h4-no-orphans` on the
  minimized worker-crash bundle, then `contract-check`.
- **`verify-evidence`** on every output directory.

## Reproducibility record

- **Source:** branch `claude/blissful-gates-63nq3i` at `5ed71c4` (code) and
  `f68bf0f` (the results).
- **Toolchain:** Rust 1.97.0 (std only) on Linux 6.18.44 x86_64, executed
  2026-12-20.
- **Tests:** `rust/src/exploration/tests.rs` (9) and
  `rust/src/app/explore_run_tests.rs` (6), among them
  `the_committed_benchmark_results_are_reproduced`, which explores every space
  again and compares the file set, every table body, and every kept scenario
  with `rust/benchmarks/results/` (`cargo test --release`: 610 unit tests, one
  ignored, and 82 parity tests, all passing).
- The minimizations and the contract were run from a scratch directory; their
  outputs are not committed. The scratch shell loop is not committed.

## Observations

**The suite** (`NAME-cells.csv`; `first` is the first found seed):

| Space | Cell | Runs | Found | Share | First | Failing checks |
|---|---|---|---|---|---|---|
| raft-power-loss | first | 100 | 0 | 0.00 | | |
| raft-power-loss | later | 100 | 99 | 0.99 | 1 | election-safety:79; one-leadership-per-term:20 |
| raft-power-loss | later-torn | 100 | 17 | 0.17 | 1 | election-safety:13; one-leadership-per-term:4 |
| raft-prevote-loss | 0 / 50 / 150 | 50 each | 0 | 0.00 | | |
| computemesh-power-sync | normal | 20 | 15 | 0.75 | 1 | h2-published-matches-record:15; h3-acknowledged-survives-restart:7 |
| computemesh-power-sync | full | 20 | 0 | 0.00 | | |
| computemesh-worker-crash | none | 10 | 0 | 0.00 | | |
| computemesh-worker-crash | crash-busy | 10 | 10 | 1.00 | 1 | h4-no-orphans:10 |
| computemesh-worker-crash | power-loss-busy | 10 | 0 | 0.00 | | |
| computemesh-worker-crash | crash-idle | 10 | 0 | 0.00 | | |
| computemesh-invariants | each of four | 10 each | 0 | 0.00 | | worker-then-coordinator: h4-no-orphans:10 |

`failing_checks` counts every failing check in the cell, the target or not. The
`computemesh-invariants` space targets invariants, and none failed; its
worker-then-coordinator schedule fails the hypothesis `h4-no-orphans` in every
run, which the space does not count as found.

Every bundle passed `verify-evidence`. Exploring again (the test) gave the same
file set, tables, and kept scenarios.

**Minimizations** (each run twice: the same steps table and the same scenario
bytes both times; both bundles verified):

| Scenario | Target | Candidates | Kept | Before | After |
|---|---|---|---|---|---|
| raft-power-loss-r101 | election-safety | 37 | 7 | jitter 1; `nodes=5 timeout=20-40 heartbeat=8 disk=8 persist=later` | jitter 0; `nodes=3 timeout=20-40 heartbeat=1 disk=5 persist=later` |
| raft-power-loss-r201 | election-safety | 38 | 8 | the same with `torn=on` | the same as r101: `torn=on` was removed |
| computemesh-worker-crash-r11 | h4-no-orphans | 47 | 14 | 2 faults, 12 tasks, horizon 1200, 3 workers | crash n3 at tick 8; 2 tasks at tick 5; horizon 9; 2 workers |
| computemesh-power-sync-r01 | h2-published-matches-record | 200 | 60 | 2 faults, 3 submissions, 18 tasks, horizon 1200, 3 workers | power loss and recover of n1 both at tick 39; 2 tasks; horizon 40; 1 worker |

Every minimized scenario kept seed 1 and still failed its target with one
violation.

**A contract.** `contract … expect=detected checks=h4-no-orphans` on the
minimized worker-crash bundle wrote its three files, and `contract-check` met
1 of 1 (exit 0), with "trace: the same as when the contract was saved".

## Analysis and limitations

- **Question 1: supported.** Every positive cell found its target, first at seed
  1. The power-sync cell found 15 of 20, as EXP-0044 did for the same family.
- **Question 2: supported** for these seeds and schedules: no control cell found
  its target. The worker-then-coordinator schedule shows why a space names its
  target: a hypothesis failed there, and an invariants space does not count it.
- **Question 3: supported** at one revision, by the test.
- **Question 4: supported** for four scenarios. The results are 1-minimal for
  the passes ADR-0049 fixes, not the smallest scenarios that fail: a pass that
  is not tried (moving one fault later, merging submissions) could shrink
  further.
- **Question 5: supported** for one minimized failure.
- **Read the minimized scenarios with care:**
  - the power-sync result has the power loss and the recover at the same tick.
    It is still a valid schedule of the model (the event order is fixed), but it
    is no longer a realistic outage; it names the window the hypothesis needs,
    not a time anyone would see;
  - the minimized Raft clusters keep `persist=later`, the cause; removing
    `torn=on` shows that the torn prefix is not needed for this seed;
  - the Raft catalog's own faults are code, not data, so a Raft minimization
    only shrinks conditions and cluster options (ADR-0049).
- **Not tested:** other models, other seed ranges, random schedules (deferred
  in ADR-0049), and a CodeProof gate on the new contract (EXP-0045 tested the
  gate on contracts of the same form).
- Finite seeded runs are evidence, not proof. A share is a property of the
  model, the schedule, and the seeds, not of any hardware or deployment.

## Run history

- **2026-12-20, first trial.** I5 uncommitted on top of `94e5093`. The same
  shares as tabled, and the same three minimizations of r101, r11, and r01.
- **2026-12-20, this record.** `5ed71c4` clean (results committed as `f68bf0f`),
  Rust 1.97.0, Linux. Results as tabled.

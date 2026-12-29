# Chronos in IntelligenceOS: the reliability and simulation engine

This is the integration plan for Chronos as the deterministic simulation and
infrastructure-reliability engine of IntelligenceOS. The decision behind it is
[ADR-0045](docs/05-decisions/0045-intelligenceos-reliability-engine.md).

The plan has two parts:

- **What Chronos is today.** Every statement is checked, with the command or
  source that shows it.
- **What it will become, milestone by milestone.** These are plans, not
  results.

| Engine | The question it answers |
|---|---|
| ComputeMesh | Where should this workload run? |
| Constellation | How should the hardware run it efficiently? |
| **Chronos** | **What happens when the infrastructure meets failures or changing conditions?** |

Chronos is an offline research and validation environment. It is not a
production dependency of any other engine, and it never runs their workloads.

## 1. Evidence classes

Every result Chronos writes, and every claim in this document, belongs to one
of four classes (ADR-0045, decision 3).

| Class | Meaning | Example | Can Chronos produce it? |
|---|---|---|---|
| Modeled behavior | What a model in Chronos says a system does, written from a cited source revision | "A ComputeMesh 1.2.1 result is accepted only if its lease matches the worker's in-flight entry" | yes |
| Simulated result | What seeded runs of a model produced, in ticks | "In 400 seeded runs, no stale result was accepted" | yes |
| Implementation test | A check of Chronos's own code | the [parity verification report](docs/06-experiments/rust-parity-verification.md) | yes |
| Production observation | Something measured on real systems | a latency measured on a ComputeMesh cluster | **no**: only cited, with its source |

**Ticks are not seconds.** A simulated duration becomes a hardware or service
duration only through a cited calibration. Without one, it is never reported
as performance.

**Finite seeded runs are evidence, not proof.** A run without violations shows
that those executions had none. It does not show that none exist.

## 2. The project today

- **The Java laboratory, v1.29, is unchanged and authoritative.** It is the
  student's defended project: pure Java, the JDK only, 788 tests, and the
  academic vault in `docs/`. Startup work does not change `src/`, `tools/`,
  fixtures, or datasets.
- **The Rust port in `rust/` is complete** (R1–R28, ADR-0041 to ADR-0044). It
  is one Cargo package that uses only the standard library.
  - Every Java command has a Rust counterpart, checked against the Java
    fixtures. Status: implementation test, verified at `f3f89e2`.
  - Java's 87 packaged-demo checks pass on both builds.
  - All 47 committed datasets are reproduced.
  - 547 unit tests and 82 parity tests pass.
- **Hosted CI does not run.** Each GitHub job stops before its first step,
  because of an account billing block that the owner must clear. Every
  "failed" run in the history is this block, not a test failure. Until it is
  cleared, verification is local and recorded in each journal entry.

The brief asks for layers that are kept apart. They map onto the existing
Rust modules:

| Layer | Module | Determinism |
|---|---|---|
| Logical time and event scheduling | `simulation` | ticks, ordered by `(time, insertion sequence)` |
| Randomness | `simulation::splitmix64` | `SplitMix64` with one keyed stream per consumer; draws are recorded |
| Network models | `network` (links, latency, regions, loss, partitions, clocks) | no sockets, no threads |
| Consensus protocols | `consensus` (Raft and its extensions) | educational; never a production service |
| Fault models | `network` (crashes, partitions, loss, drift), `consensus::disk` (power loss, torn writes) | seeded |
| Invariant monitors | `consensus::invariants` | checked over the whole trace |
| Experiment execution | `experiment`, `app::run_file` (record, replay) | plans, seeds, replay from data alone |
| Reporting and evidence | `experiment::table`, `chart`, `evidence`, `provenance`, `digest`, `acceptance` | tables, charts, manifests, SHA-256, CodeProof reports (unsealed) |
| Exploration | `exploration`, `exploration::minimize` | space files, explore and minimize, the fault benchmark suite |
| IntelligenceOS evidence | `envelope` | evidence envelopes v1 for the IntelligenceOS ledger |
| Differential verification | `differential` | predictions from model sweeps and verdicts against observation files (ADR-0052 D1); no process started |

## 3. ComputeMesh: the highest-priority integration

### What ComputeMesh actually does

This is modeled behavior, read from source. The source is ComputeMesh v1.2.1
at `4108eea9b005a4f7e371ad1a6b31079a436375e6`, read-only on 2026-12-19. The
paths below are in that repository.

- **One coordinator, no replication.** It keeps a single process with its
  state in SQLite (WAL).
  - A replicated, highly available coordinator is listed as "Not planned"
    (`ROADMAP.md`).
  - Raft was considered and rejected (`docs/architecture.md`).
- **Workers register over TLS** with `HelloWorker` and receive a `Welcome`.
  The welcome carries a worker id and a 128-bit session secret.
  - Worker ids restart from 1 with each coordinator process
    (`src/coordinator.rs`).
  - Workers send a heartbeat every 3 s. The coordinator evicts a session
    silent for 15 s. A worker drops a coordinator silent for 20 s and kills
    its tasks (`src/worker.rs:82-83`, `src/coordinator.rs:122`).
- **Placement is deterministic.** Jobs are taken in id order and each job's
  tasks in queue order.
  - Each task goes to the worker with the most free slots that fits it;
    ties go to the lowest id.
  - Slots, memory, and GPUs are reserved per assignment (`src/scheduler.rs`).
- **A lease is a fencing number:** `epoch << 40 | counter`
  (`src/persist.rs:35-38`). The epoch is a restart counter persisted at every
  start.
  - **A lease has no duration and does not expire.** It ends when its task
    completes, when its worker's session ends, or when the job is cancelled.
- **A result is accepted only if** the sending session still holds that task
  under exactly that lease, and the task is Running or Cancelled
  (`src/scheduler.rs`, `complete`). Anything else is ignored as stale.
- **Retries:**
  - A failed attempt goes to the back of the queue; there are 3 attempts by
    default.
  - A task lost with its worker goes to the front, up to 5 losses
    (`MAX_LOSSES`).
  - There is no backoff.
- **Cancellation is final.** Running tasks get an `Abort` matched on job, slot,
  and lease.
- **Acknowledgments:**
  - `Submitted` and the cancel `Ok` are sent after their database commit.
  - Task results are never acknowledged to workers. A coordinator crash can
    lose an accepted result, and the task then runs again (at least once).
- **Outputs are published in stages.**
  - Uploaded outputs are pinned as `candidate:<lease>`.
  - They are published as `job:<id>` only for an accepted, successful
    result, after the batch holding it commits.
  - At start, the coordinator reconciles the pins.
- **After a restart,** Running tasks become Pending, and every old session is
  gone.

The full reading, with its message table, constants, and eleven invariants, is
[ComputeMesh 1.2.1: the coordination protocol](docs/02-architecture/computemesh-1.2.1-protocol.md).

The reading also notes edge cases where the code appears to
guarantee less than its documentation says. They are worth exploring, and
nothing is concluded about them yet:

- A failed result batch followed by a successful finish-mark batch could mark
  a job `durable` with a result missing (`src/persist.rs:163-167`).
- Outputs are published "once the batch holding their results has been
  committed (or has failed)" (`src/coordinator.rs:300-302`).

### The brief's scenarios against ComputeMesh 1.2.1

| Scenario in the brief | As it exists in 1.2.1 | Invariant to check |
|---|---|---|
| Coordinator crash | restart: epoch +1, Running → Pending, sessions dropped | every job acknowledged as submitted is recovered; a job reported `durable` keeps its outcomes |
| Worker network partition | eviction after 15 s; the worker kills its tasks at 20 s | a result from an ended session is never accepted, and its outputs are never published |
| Duplicate task execution | two runs overlap during a partition window | only the current lease's result is accepted and published |
| Coordinator failover | not in 1.2.1 (one coordinator) | **a design study**: replicated coordinator variants, labeled as hypothetical |
| Network congestion | per-connection FIFO; a 30 s write deadline | reservations never exceed worker capacity |
| Clock drift | leases are untimed; only silence detectors use clocks | eviction and kill bounds hold under drifted clocks |
| Storage failure | group commit; batches retried one by one | durable acknowledgments match committed state |
| Worker churn | losses capped at 5; no backoff | bounded retries; no task requeued after cancel |

The brief's "expired lease" becomes "a lease ended by session loss". Timed
leases may be studied later as a separate, labeled design variant
(ADR-0045, alternatives).

### What the adapter is (I3, done: [ADR-0047](docs/05-decisions/0047-computemesh-model.md))

- A model of ComputeMesh 1.2.1 inside Chronos's engine.
- The actors and messages are those above.
- The timing constants are those of the source, expressed in ticks.
- Faults:
  - coordinator crash and restart;
  - worker crash;
  - partition;
  - message loss;
  - commit failure;
  - power loss.
- Invariant monitors:
  - one holder per running task;
  - resource accounting;
  - result fencing;
  - lease uniqueness;
  - one terminal outcome per assignment;
  - bounded retries;
  - cancellation is final;
  - durable acknowledgments;
  - durable means stable;
  - lease-fenced publication;
  - no candidates from an ended lease.
- **It does not talk to ComputeMesh processes.** Differential tests against
  real processes belong to ComputeMesh's own repository, under its review.

### Replicated coordinators (research)

ComputeMesh does not plan high availability. Chronos can still study it
safely: what a replicated coordinator would have to preserve (fencing,
reservations, durable acknowledgments, single publication), using Raft as
one *modeled* option.

The result of such a study is a design argument. It is not an
implementation, and Chronos's Raft is never deployed.

## 4. CodeProof: evidence that gates changes

This is modeled behavior, read from source. The source is CodeProof 0.34.0 at
`6682300720b7286db16330cbbecf5c420e3265d1`, read-only on 2026-12-19.

- **CodeProof's gate reads acceptance reports, schema `1.0.0`**
  (`src/accept/evidence.rs`). A report has:
  - `subject`, `checks`, `sources`, and `limitations`;
  - a verdict that CodeProof recomputes;
  - an optional `seal`.
- **A check has these fields:** `id`, `title`, `kind`, `verdict` (`pass`,
  `fail`, `inconclusive`, `info`), `measurements` (string to number),
  `attributes` (string to string), `evidence`, `reasons`, and an optional
  `estimate`.
- **There are no typed fields for seeds, schedules, or counterexamples.**
  Unknown fields are silently dropped when a report is sealed.
- **Missing evidence never passes.** A report with no passing check is
  inconclusive.

What Chronos writes (I4, done: [ADR-0048](docs/05-decisions/0048-codeproof-acceptance-reports.md)):

- **`accept MANIFEST|DIR OUT [at=TIME]`**: one acceptance report per verified
  `scenario` bundle, `OUT/NAME-acceptance.json`. Plans are not converted yet.
- `subject`: `{kind: "software", name: "chronos/raft" or
  "chronos/computemesh-1.2.1-model", version: <commit>, digest: "sha256:<sources>"}`.
  The subject is Chronos's code, never ComputeMesh.
- One check per invariant or hypothesis of the run:
  - `kind: "observed"`; id `chronos.<scenario>.<check>`;
  - verdict `pass` or `fail` for an exercised invariant; `info` for an
    unexercised invariant, a hypothesis, and ComputeMesh's measurements;
  - measurements `violations` and `observations`;
  - attributes `tool`, `tool_version`, `source_revision`, `evidence_class`
    (`simulated result`), `seed`, `scenario`, `scenario_sha256` (the scenario
    file holds the whole schedule, so it stands in for `schedule_sha256`),
    `trace_sha256`, `trace_lines`, and `replay_command`;
  - a failure's `reasons` begin with `counterexample:`;
  - `evidence` names the invariant report, the trace, and the run file when
    there is one.
- `limitations` says the results are simulated, from finite seeded runs, not a
  proof, and unsealed.
- **Chronos never seals, signs, or claims `formal`.** CodeProof 0.34.0 grades
  its reports `unverified`
  ([EXP-0045](docs/06-experiments/EXP-0045-codeproof-acceptance.md)).

A **regression contract** is a saved counterexample:

- `contract MANIFEST DIR expect=fixed|detected` writes `scenario.json` (the
  scenario file, byte for byte), `contract.json` (`chronos-contract/1`), and
  `codeproof.policy.toml`.
- `contract-check DIR OUT` reruns the scenario and writes a contract report
  whose checks, `chronos.contract.<scenario>.<check>.<mode>`, pass when the
  expectation held.
- The policy requires those checks to pass. CodeProof never lets a failed
  check satisfy a rule, so Chronos judges the expectation and the policy gates
  on the judgement.
- The rule belongs in CodeProof's pipeline, pinned by its digest, not with the
  change it judges. Typed schedule fields would be a CodeProof schema change,
  proposed there.

## 5. Fault exploration and benchmarks (I5, done)

I5 is done: [ADR-0049](docs/05-decisions/0049-fault-exploration-and-minimization.md),
[EXP-0046](docs/06-experiments/EXP-0046-fault-benchmarks.md).

- **Bounded exploration.** `explore SPACE DIR` runs every point of a
  `chronos-space/1` file: a base scenario, up to 8 axes of explicit values
  (fault schedules, cluster options, sync modes, network conditions), and a
  seed range, at most 10,000 runs. Every run is a scenario file, so it is
  independent and replayable. It writes a runs table, a cells table (found
  share, first found seed, failing checks), the first found runs of each cell
  as scenario files, and an evidence bundle.
  - The brief's illustrative matrix (100 seeds × 5 faults × 4 topologies × 3
    policies, 6,000 runs) fits this shape. ComputeMesh could distribute such
    runs as ordinary jobs later; Chronos opens no sockets.
- **Minimization.** `minimize SCENARIO DIR [check=ID]` shrinks a failing
  scenario while its target check still fails: fewer faults and work, earlier
  faults, fewer tasks, a shorter horizon, fewer workers, a calmer network, and
  for Raft fewer and smaller cluster options. The seed never changes; the
  result is 1-minimal for these passes, not the smallest possible. Its
  `scenario` bundle goes straight to `contract` (I4).
- **The benchmark suite** is `rust/benchmarks/`: five spaces, positive and
  control, with results committed in `rust/benchmarks/results/` and a test
  that reproduces them. A benchmark here measures how often the model finds
  its target, and after how many seeds. It never measures hardware speed, and
  wall time is never recorded.

## 6. Other partners: specifications only

- **Constellation.**
  - Chronos could model execution and transfer costs, memory pressure, device
    failures, and fallbacks, but only from calibrated measurements with
    their sources. Constellation Phase 0 is frozen, and its G1/G2 gates are
    not passed.
  - Simulated placements are never reported as measured gains.
  - No model of costs is built until calibration data exists. ADR-0075 models
    only how the executor recovers from faults, without costs or times.
- **AegisQ and Sandbox.** These are scenarios to put to their owners and
  reviewers, not implementations:
  - revocation during a partition;
  - stale policy at a worker;
  - an audit service that is unavailable (fail closed);
  - key rotation under load;
  - approval revoked mid-execution;
  - a duplicate external action.

  Chronos implements no cryptography and no policy engine, and satisfies no
  review gate (G-SEC, G-CRYPTO, P0a/P0b). It writes no reviews or signoffs.
- **NeuralSurgeon.** The infrastructure around training could be modeled:
  slow workers, lost checkpoint uploads, interrupted branches, delayed
  metrics, duplicate experiments. Model behavior stays NeuralSurgeon's.

## 7. Reliability Studio (I6, done)

I6 is done: [ADR-0050](docs/05-decisions/0050-reliability-studio-and-envelopes.md),
[EXP-0047](docs/06-experiments/EXP-0047-intelligenceos-envelopes.md), and the
[Reliability Studio specification](RELIABILITY_STUDIO_SPEC.md).

- **IntelligenceOS was inspected** read-only at `cc06e28` (2026-12-17). It
  already has an evidence envelope v1, a hash-chained ledger with posture and
  gates, and a Studio whose capability register labels every feature `live`,
  `bridge`, `experimental`, `design-only`, or `review-gated`. Its brand
  registry names Chronos as the engine of "Rehearsal", maturity `research`.
- **Chronos writes IntelligenceOS's format, not a new one.**
  `envelope MANIFEST|DIR OUT [bind=REPO]` turns verified `scenario`, `explore`,
  and `minimize` bundles into envelopes: source `chronos`, subject
  `simulation:MODEL/NAME`, kinds `simulation_run`, `simulation_exploration`,
  and `simulation_minimization`, with IntelligenceOS's never-fake-a-pass rules.
  An operator ingests them with `intelos ingest envelope FILE`; Chronos calls
  nothing.
- **The specification** proposes the Rehearsal views (evidence, run, time axis,
  topology, faults, exploration, minimization, replay, editor), the files and
  fields each reads, register entries, labels that cannot be removed, and
  acceptance criteria. The Studio code stays IntelligenceOS's; none was written.
- **Found:** a simulation that fails by design makes a workspace's posture
  FAIL. Designed counterexamples belong in contracts or in a workspace kept for
  simulations until posture can set a source aside.

## 8. Milestones

| Brief priority | Item | Milestone | Status |
|---|---|---|---|
| P0 | Complete Rust parity with Java | R1–R28; I1 | **done** (implementation test, `f3f89e2`) |
| P0 | Preserve reproducible traces and fixtures | all | **holding**: no Java fixture or dataset changed |
| P0 | Fix Rust-port CI failures | I1 | **blocked on the owner**: billing; no test failure exists |
| P1 | Versioned scenario and trace interfaces | I2 | **done** (implementation test; [ADR-0046](docs/05-decisions/0046-scenario-interface-and-reports.md)) |
| P1 | ComputeMesh lease and coordinator model | I3 | **done** (simulated result about a model; [ADR-0047](docs/05-decisions/0047-computemesh-model.md), [EXP-0044](docs/06-experiments/EXP-0044-computemesh-model.md)) |
| P1 | CodeProof invariant and evidence integration | I4 | **done** (implementation tests and a local CodeProof 0.34.0 gate; [ADR-0048](docs/05-decisions/0048-codeproof-acceptance-reports.md), [EXP-0045](docs/06-experiments/EXP-0045-codeproof-acceptance.md)) |
| P1 | Automated fault-schedule generation | I5 | **done** as explicit schedules in space files (simulated results; [ADR-0049](docs/05-decisions/0049-fault-exploration-and-minimization.md)); drawn schedules deferred |
| P2 | Counterexample minimization; bounded exploration | I5 | **done** (implementation tests and a committed benchmark suite; [EXP-0046](docs/06-experiments/EXP-0046-fault-benchmarks.md)) |
| P2 | Differential testing against real ComputeMesh | D1–D5 | **D1–D5 done** ([ADR-0052](docs/05-decisions/0052-computemesh-real-system-differential.md)): `predict` and `compare`, files only, in Chronos; the harness as a draft pull request in ComputeMesh (`tests/differential/`, Marioiubas/computemesh#16); one real run per area ([EXP-0048](docs/06-experiments/EXP-0048-computemesh-differential-smoke.md), implementation tests on one host); ten runs each of cancellation and worker loss, SIGSTOP included, with no discrepancy ([EXP-0049](docs/06-experiments/EXP-0049-computemesh-cancel-and-worker-loss.md)); stale leases and publication, ten runs each, with stale-partition's discrepancy traced to the harness's join race and gone in a control ([EXP-0050](docs/06-experiments/EXP-0050-computemesh-stale-leases-and-publication.md)); every discrepancy triaged as a harness error, no ComputeMesh defect, and all five scenarios agree at the final harness ([EXP-0051](docs/06-experiments/EXP-0051-computemesh-differential-summary.md)) |
| P2 | Constellation and security simulations | — | specifications (section 6) |
| P3 | Calibrated digital twins; policy discovery; Studio | I6 and later | **Studio specification done** with an envelope data path ([ADR-0050](docs/05-decisions/0050-reliability-studio-and-envelopes.md), [EXP-0047](docs/06-experiments/EXP-0047-intelligenceos-envelopes.md)); views unbuilt; twins and policy discovery not started |

## 9. Questions for the owner

1. **CI billing.** Clearing the GitHub Actions block would restore hosted,
   independent runs of both jobs.
2. **Dependencies.** Should the commercial Rust code keep ADR-0041's
   standard-library-only rule? Changing it needs an ADR and your choice.
3. **The shared contract directory.** The context file proposes canonical
   interface definitions in IntelligenceOS. Chronos's formats (I2, I4) stay
   in this repository until you approve a shared location.
4. **Licensing.** ComputeMesh is MIT/Apache-2.0 and CodeProof MIT in the
   snapshots read. The Chronos model is written from reading their source,
   with no code copied. Chronos's `LICENSE` says "project licensing pending"
   (all rights reserved), so the choice is yours. Nothing here changes it.

**Answered 2026-12-20 by the owner
([ADR-0051](docs/05-decisions/0051-shared-simulation-evidence-contract.md)):**

1. **CI.** The owner will address the billing block. Independent CI
   acceptance is not claimed until both the Java and the Rust job actually
   run and pass.
2. **Dependencies.** The standard-library-only rule stays. An exception needs
   an ADR with measured benefits, a dependency review, and its
   reproducibility implications.
3. **Shared contracts.** `intelligenceos/contracts/` is approved. The
   envelope is its first contract, `chronos.simulation-evidence/1`. Chronos
   is producer and semantic owner, and no duplicate canonical schema is kept
   here. Acceptance contracts and authoritative release pins stay with
   Noetform Assurance.
4. **Licensing.** Chronos stays private and proprietary, and the
   rights-reserved notice is unchanged. No open-source licence is applied
   without further approval.

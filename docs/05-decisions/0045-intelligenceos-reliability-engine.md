---
title: "ADR-0045 — Chronos as the IntelligenceOS reliability engine: boundaries, evidence classes, and milestones"
type: adr
status: accepted
created: 2026-12-19
updated: 2026-12-19
tags: [chronos]
---

# ADR-0045 — Chronos as the IntelligenceOS reliability engine: boundaries, evidence classes, and milestones

## Context

The owner asked for Chronos to become the deterministic simulation and
infrastructure-reliability engine of IntelligenceOS, "after the Rust migration".
R28 finished the port ([ADR-0044](0044-rust-render-and-terminal-lab.md)). The
[parity verification report](../06-experiments/rust-parity-verification.md)
re-checks the whole port at one revision.

The brief lists eight deliverables:

- an integration document;
- a parity report;
- a versioned scenario interface;
- machine-readable trace and invariant reports;
- a ComputeMesh adapter;
- CodeProof evidence integration;
- a fault benchmark suite;
- a Reliability Studio specification.

It also sets constraints:

- keep the Java v1.29 project, its documentation, datasets, and fixtures
  unchanged;
- never deploy the educational Raft as a production service;
- never present simulated performance as measured performance;
- keep every security and cryptographic review gate;
- distinguish modeled behavior, simulated results, implementation tests, and
  production observations.

The startup's context file adds more:

- no deployment, publishing, spending, outreach, or visibility changes without
  the owner;
- no agent-written reviews or signoffs;
- inspect each partner repository before integrating with it;
- do not invent a competing schema where one exists.

Two partners were inspected read-only for this decision:

- **ComputeMesh**, v1.2.1 at `4108eea`;
- **CodeProof**, 0.34.0 at `6682300`.

The [integration document](../../CHRONOS_STARTUP_INTEGRATION.md) gives the
findings with citations. Two of them shape this decision:

- **A ComputeMesh lease never expires on a timer.** A lease number
  (`epoch << 40 | counter`) fences an attempt for as long as its worker's
  session lives. A model with timed leases would be modeling another system.
- **CodeProof already reads a general evidence format,** the acceptance report,
  schema 1.0.0. It has no typed fields for seeds, schedules, or
  counterexamples. It silently drops fields it does not know.

## Decision

1. **Separation stays as it is.**
   - The Java project (`src/`, `tools/`, fixtures, datasets) and the academic
     vault's existing records are not changed for startup work.
   - Startup work goes into `rust/`, new notes, and the root
     `CHRONOS_STARTUP_INTEGRATION.md`.
   - The vault's status, handoff, backlog, and indexes are updated as they are
     for every milestone.
2. **One Cargo package, standard library only.**
   - ADR-0041's rule holds. New areas become modules of the same package:
     `scenario` and a ComputeMesh model. Reports for other tools extend the
     existing `evidence` module (R26), with its JSON writer.
   - The brief suggests reconsidering dependencies "once the port is
     complete". That change needs its own ADR and the owner's choice. This
     ADR does not make it.
3. **Every result Chronos writes names its evidence class.** There are four
   classes:
   - **modeled behavior**: what a model in Chronos says the system does,
     written from a cited source revision;
   - **simulated result**: what seeded runs of a model produced;
   - **implementation test**: a check of Chronos's own code, such as parity
     or unit tests;
   - **production observation**: Chronos never produces this class. It may
     only refer to one that was recorded elsewhere, with its source.

   Simulated time is in ticks. A tick is not a measured second unless a cited
   calibration maps it to one. No simulated duration is reported as hardware
   or service performance.
4. **Integrations model; they do not connect.**
   - The ComputeMesh adapter is a model of a pinned revision, re-derived from
     its source. It is not ComputeMesh code and does not talk to ComputeMesh
     processes: no sockets (CLAUDE.md).
   - Differential testing against real processes belongs to a later milestone.
     It would run from ComputeMesh's side.
   - The educational Raft may be used to *study* replicated coordinator
     designs. It is never proposed as ComputeMesh's consensus
     implementation.
5. **CodeProof gets its own format.**
   - Chronos will write acceptance reports, schema 1.0.0, with checks of kind
     `observed`. Seeds, schedules, digests, and counterexamples go in each
     check's `attributes`, `measurements`, `evidence`, and `reasons`.
   - Chronos never writes a `seal` or a signature and never claims `formal` or
     `proven`. Sealing and signing stay with CodeProof's key holders.
   - Typed fields for schedules belong to a CodeProof change, proposed there
     and not made here.
6. **Security scenarios stay specifications.**
   - AegisQ and Sandbox scenarios are written as questions for their owners
     and reviewers.
   - Chronos implements no cryptography and no policy engine, and its runs
     satisfy no review gate.
7. **Milestones, each with its own ADR, finished and verified before the
   next:**

   | Milestone | Content | Deliverable |
   |---|---|---|
   | I1 | Parity verification, partner inspection, this plan | integration document, parity report |
   | I2 | `chronos-scenario/1` and JSON trace and invariant reports for the Raft scenarios | versioned scenario interface, machine-readable reports |
   | I3 | A ComputeMesh v1.2.1 model: workers, placement, leases, retries, cancellation, publication, coordinator restarts, partitions, commit failures, with its invariants | ComputeMesh adapter |
   | I4 | Acceptance reports for CodeProof, and regression contracts from saved counterexamples | CodeProof evidence integration |
   | I5 | Bounded fault exploration, counterexample minimization, and a seeded fault benchmark suite with committed results | fault benchmark suite |
   | I6 | The Reliability Studio specification over I2's reports | Reliability Studio spec |

   Constellation, NeuralSurgeon, and security scenarios get specifications in
   the integration document. They get models only after calibrated data, or
   their owners' review requirements, exist.
8. **Hosted CI stays as it is.**
   - Runs fail before any step because of the account's billing block. That
     is the owner's to clear.
   - The independent checks are local: Java's `verify`, the Rust suite, and
     `ParitySweep` on each build. Each milestone journal records them.

## Consequences

- Chronos gains interfaces other projects can consume, without changing the
  Java laboratory the student defends.
- The ComputeMesh model must be rebuilt when ComputeMesh's protocol changes.
  It names the revision it models, and a newer ComputeMesh is not assumed to
  match it.
- CodeProof will grade Chronos's reports `unverified` until someone with an
  evidence key seals them. This is intended.
- Each milestone adds no external dependency. Writing JSON by hand is the
  cost.

## Alternatives considered

- **Split the package into the brief's eight crates now.** Rejected. The brief
  itself advises against splitting prematurely, and the modules can move into
  crates later without changing their interfaces.
- **Model timed leases, as in the brief's scenario table.** Rejected.
  ComputeMesh 1.2.1 has none. The brief's "expired lease" scenarios are
  modeled as leases ended by session loss. Timed leases can be studied as a
  separate, labeled design variant.
- **A Chronos-specific evidence schema for CodeProof.** Rejected. CodeProof
  already reads acceptance reports, and the context file asks for no
  competing schema.
- **Connect to running ComputeMesh processes now.** Rejected: sockets are
  forbidden here, and such tests belong in ComputeMesh with its own review.

## Related

- [ADR-0041](0041-rust-port.md)
- [ADR-0042](0042-rust-charts-and-provenance.md)
- [ADR-0043](0043-rust-run-files.md)
- [ADR-0044](0044-rust-render-and-terminal-lab.md)
- [Integration document](../../CHRONOS_STARTUP_INTEGRATION.md)
- [Parity verification report](../06-experiments/rust-parity-verification.md)

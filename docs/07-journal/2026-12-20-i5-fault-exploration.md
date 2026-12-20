---
title: "2026-12-20 — I5: bounded fault exploration, minimization, and a fault benchmark suite"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — I5: bounded fault exploration, minimization, and a fault benchmark suite

## Intent

The owner asked: "Start I5". I5 is the fifth IntelligenceOS milestone of
[ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md): explore
fault schedules in bounded spaces, shrink the failures found, and keep a seeded
benchmark suite with committed results. The decision is
[ADR-0049](../05-decisions/0049-fault-exploration-and-minimization.md), written
before the code. The evidence is
[EXP-0046](../06-experiments/EXP-0046-fault-benchmarks.md).

## Changes and rationale

- **`rust/src/exploration/`** (new module, pure, std only):
  - `Space`: parses `chronos-space/1` (a base scenario, axes of explicit values
    at dotted paths, a seed range, a target, `keep`), with bounds of 10,000
    runs, 8 axes, and 64 values per axis. It enumerates the points in a fixed
    order (first axis outermost, seeds innermost) and writes each point as a
    `chronos-scenario/1` file named `<space>-r<k>`.
  - `Outcome`, the runs table, and the cells table: found share, first found
    seed, runs to the first, and the failing checks with counts.
  - `minimize`: fixed passes in a fixed order, to a fixpoint, under a budget.
    A candidate is kept only if it parses, runs, and its target check still
    fails. ComputeMesh passes: fewer faults and work items, earlier faults,
    fewer tasks, a shorter horizon, fewer workers, a calmer network. Raft
    passes: calmer conditions and fewer or smaller cluster options, because
    the Raft catalog's faults are code that Java's fixtures pin.
- **`rust/src/app/explore_run.rs`:** the commands. `explore` checks every
  generated scenario before it runs any, so a bad space writes nothing.
  `minimize` picks its target (named, or the first failing invariant, then
  hypothesis), refuses a scenario whose target does not fail, and runs the
  minimized scenario's own bundle so `contract` can take it.
- **Evidence:** three new CSV kinds and a `scenario-file` kind, which
  `verify-evidence` parses as a scenario. A kept scenario is written flat in
  `DIR`, because a bundle holds plain names only; ADR-0049 was corrected to say
  so before it was committed.
- **`rust/benchmarks/`:** five spaces, positive and control, and their results,
  generated at the clean revision `5ed71c4` and committed in `f68bf0f`.
- **Why explicit schedules and not drawn ones:** every run's schedule is then
  in a reviewable file, and the space itself is the record of what was tried.
  A generator that writes space files can come later.
- **Why the seed never changes while minimizing:** another seed is another
  execution, not a smaller one.

## Corrections made during the work

- A test's cluster value `nodes=3` was refused by the scenario parser, which
  needs a full cluster line; the test now uses full lines.
- `crate::experiment::table` is private; the module uses the re-exported
  `ResultTable`.

## Verification

- **`cargo fmt`; `cargo clippy --release --all-targets`:** no warnings.
- **`cargo test --release`:** 610 unit tests (1 ignored, EXP-0044's sweep) and
  82 parity tests pass, among them 9 exploration tests and 6 command tests, one
  of which explores the whole suite again and compares it with the committed
  results.
- **EXP-0046, at `5ed71c4` with a clean tree:** every positive cell found its
  target from seed 1, and no control cell did; four minimizations were
  deterministic, kept seed 1, and still failed their targets; one minimized
  failure became a contract that `contract-check` met.
- **`java rust/tests/jdk/ParitySweep.java rust/target/release/chronos`:**
  `checks=87 failures=0`.
- **`java tools/Chronos.java verify`:** passes, with 788 tests, the
  architecture rules, the vault's Markdown files and local links, and the
  packaged demos against their fixtures (Temurin JDK 25, Linux).

## Limitations

- **Simulated results over finite seeds.** A control cell that found nothing is
  evidence for its seeds and schedules, not a proof. No wall time is recorded.
- **1-minimal, not minimum.** A minimized scenario is as small as the fixed
  passes make it. Some results are valid but unrealistic, such as a power loss
  and a recover at the same tick.
- **Not done:** drawn schedules, ddmin over long fault lists, distribution of
  runs, and a CodeProof gate on the new contract (EXP-0045 covered the form).
- **Not reviewed.** The code was written by an AI assistant (Claude) and has
  not been independently reviewed.
- **Hosted CI is still blocked** by the account's billing.

## Next

I6: the Reliability Studio specification, with its own ADR first.

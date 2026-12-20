---
title: "2026-12-20 — D1: predictions, observations, and verdicts"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — D1: predictions, observations, and verdicts

## Intent

The owner accepted [ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md)
("Accept and start D1"). D1 is the Chronos half of real-system differential
verification. It needs no real run, so it went ahead while the ADR's five
questions stay open.

## Changes and rationale

- **Code.** `rust/src/differential/` and `rust/src/app/differential_run.rs`:
  - `predict SCENARIO DIR [runs=N]` sweeps a ComputeMesh scenario over seeds
    and writes a `chronos-prediction/1` file;
  - `compare PREDICTION OBSERVATION... DIR` reads `chronos-observation/1` files
    and writes a `chronos-differential/1` report and table, with one verdict per
    property per observed run.
- **Evidence kinds.** `verify-evidence` knows the new kinds (`prediction`,
  `differential-report`, `differential-table`).
- **Scenarios.** `rust/differential/` holds one scenario per area of ADR-0052
  §4.
- **Fixtures.** Also in `rust/differential/`: two hand-written observation
  fixtures. They carry their own evidence class, `fixture (hand-written, no
  real run)`, so that no test input can pass for a real run.
- **Choices beyond the ADR's text**, recorded in its "D1 as built" section:
  - the sweep varies seeds only;
  - observations may report counts but not tick measurements;
  - the fixture evidence class.

## Verification

All in `rust/`, Rust 1.97.0, Linux:

- `cargo fmt --check`: clean.
- `cargo clippy --release --all-targets -- -D warnings`: clean.
- `cargo test --release`: 629 unit tests passed (11 new, 1 ignored as before)
  and 82 parity tests passed.
- **The tests catch a weaker rule.** With the verdict rule weakened (any pass
  agrees), 3 of the new tests failed. The rule was then restored.
- **The command by hand.** `compare` on the hand-written fixtures exited 0 on
  the agreeing file, 1 on the discrepancy file (4 discrepancies) and 2 on a
  file that is not JSON. `verify-evidence` verified each bundle.
- `java tools/Chronos.java check-docs`: PASS (234 Markdown files, 2463 local links).
- **Nothing else changed.** No Java file, fixture or dataset changed. No
  ComputeMesh process was started.

## Limitations and next step

- **The predictions are simulated results** over 20 seeds each.
- **The fixtures are hand-written** and say nothing about ComputeMesh.
- **D2** (the harness: separate `cmesh` processes, SIGKILL, SIGSTOP and
  SIGCONT, a half-open relay) needs the owner's answers to ADR-0052's
  questions 1–3: where the harness lives, whether this session may build and
  run ComputeMesh, and the target revision.

## AI assistance

The code, tests, fixtures and notes were written by an AI agent at the owner's
request. They are for the owner's review.

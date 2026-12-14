---
title: "2026-12-14 — R1: the engine in Rust"
type: journal
status: verified
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# 2026-12-14 — R1: the engine in Rust

## Intent

The owner asked to rewrite the project in Rust and chose a full rewrite in a
parallel tree, keeping the Java version
([ADR-0041](../05-decisions/0041-rust-port.md)). R1 ports the engine.

## Changes and rationale

- **`rust/`**: one Cargo package, standard library only.
  - `core`: `SimTime` and `NodeId`.
  - `simulation`: the scheduler and `SplitMix64`.
  - The binary runs the `ordering` demo.
- **Errors are values.** Java's `IllegalArgumentException` and
  `IllegalStateException` become `Error::Argument` and `Error::State`. An
  action that returns an error freezes the scheduler, as a thrown exception
  does in Java.
- **Actions receive the scheduler.** Where a Java lambda captures the
  scheduler, a Rust action gets `&mut DeterministicScheduler<C>` and the shared
  context `&mut C`. Ownership forbids capturing the scheduler, and this keeps
  the same order and the same recursion guard.
- **`SplitMix64` wraps as Java's `long` does**, so both ports draw the same
  values. The published reference outputs are among the ported tests.

## Verification

- `cargo test --release` in `rust/`: 25 unit tests (every Java test case of
  `SimTime`, `NodeId`, `DeterministicScheduler`, and `SplitMix64`, except the
  null-argument and checked-exception cases, which Rust's types rule out) and
  the parity list: `ordering` prints `ordering.trace` byte for byte, twice.
  `cargo clippy --all-targets` reports nothing.
- `java tools/Chronos.java verify` still passes on Temurin 25.0.5.1 (788
  tests); nothing under `src/` or `tools/` changed.

## Findings and limitations

- This container no longer had JDK 25 (the earlier session's lived in its
  scratch space); a fresh Temurin 25.0.5.1 was installed there for the Java
  check.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R2: the network (`SimulatedNetwork`, topology, traces, faults, seeded jitter and
loss) and the `flood` demos' parity.

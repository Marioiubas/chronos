---
title: "2026-12-14 — R2: the network and the flood in Rust"
type: journal
status: verified
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# 2026-12-14 — R2: the network and the flood in Rust

## Intent

The owner asked to continue the Rust port with R2
([ADR-0041](../05-decisions/0041-rust-port.md)). R2 ports the `network` package
and the two `flood` demos.

## Changes and rationale

- **`rust/src/network`**: the whole Java package.
  - Values: `Link`, `Message`, `NetworkConditions`, `DropReason`,
    `TraceEvent`, `Control`, `StreamDraws`.
  - `Topology`, `Mesh`, and the node clock.
  - `SimulatedNetwork`: link streams (loss, then jitter), node and disk
    streams, clock drift, timers on each node's clock, crashes, partitions,
    clock changes, client inputs, and the control log.
  - The `chronos-trace/4` format.
- **`rust/src/app`**: the `flood-once` scenario and the shared parsing of
  `seed=`, `jitter=`, `loss=`, `drift=`, and `bandwidth=`, with the Java
  messages.
- **The binary** runs `flood` and runs it by default, as Java does. Like
  Java's `select`, it checks the arguments before anything runs. An argument
  error prints the message and the Java usage text and exits 2; a failure
  during a run exits 1.
- **One body type per protocol.** The Java network takes any `MessageBody`
  and any `Observation`. The port is generic over a `Protocol` that names one
  body type and one note type, so later milestones match on an enum instead
  of testing classes. Bodies are shared (`Rc`), never copied, between the
  trace and the delivery.
- **Ownership replaces two runtime checks.**
  - A `NodeContext` exists only during its own node's callback, so a node
    cannot act for another node or after its callback.
  - The scenario controls are methods of `SimulatedNetwork`, which a callback
    cannot reach.
  - During a callback the node's behavior is taken out of the network and put
    back afterwards, so the callback can borrow the rest of the network.
  - The Java tests of those checks therefore have no port; neither do its
    tests of null arguments and of shared behavior instances.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **`cargo test --release` in `rust/`:**
  - 82 unit tests. The 57 new ones port the Java network tests with their
    expected values, for example:
    - the drift rates 758 and 713 at seed 0, and their timer ticks;
    - the seeded draw-rule oracle;
    - the bandwidth arrival ticks;
    - the control log's order and merged runs.
  - 5 parity tests. With no arguments and with `flood`, the binary prints
    `flood-once.trace`; with `flood seed=42 jitter=3 loss=150` it prints
    `flood-seeded.trace`. Each prints byte for byte, twice. Four invalid
    command lines give the Java message and status 2.
- **`cargo clippy --release --all-targets`:** nothing reported.
- **A differential run against the Java jar:** 96 flood variants matched in
  stdout, stderr, and exit status, and so did 6 invalid command lines. The
  variants were seeds 0, 1, 7, 42, -5, and `Long.MAX_VALUE`, jitter 0, 1, 3,
  and 10, and loss 0, 150, 500, and 1000. The jar was built from the
  unchanged Java sources.
- **`java tools/Chronos.java verify`:** still passes, with 788 tests. Nothing
  under `src/` or `tools/` changed.

## Findings and limitations

- Java's `Long.parseLong` also reads non-ASCII digits. The port refuses them.
  An option written in such digits is the only known difference in behavior.
- The finite differential run is evidence, not proof of equivalence.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R3: Raft elections (`RaftNode` and `RaftCluster`, the election timer and
votes) and the `raft` demo's parity.

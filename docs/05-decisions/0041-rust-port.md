---
title: "ADR-0041 — A parallel Rust port, checked against the Java fixtures (R-series)"
type: adr
status: accepted
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# ADR-0041 — A parallel Rust port, checked against the Java fixtures (R-series)

## Context

On 2026-12-14 the owner asked to rewrite the whole project in Rust. Asked how,
they chose to rewrite all of it in a parallel tree and keep the Java version.

The Java project is the one the vault, the study path, and the defense describe,
and the course is a Java OOP course ([ADR-0005](0005-jdk-only-project.md),
[ADR-0040](0040-ready-to-defend.md)). It holds about 22 000 lines of main code,
788 tests, 117 fixture files (about 70 commands `verify` checks), and 47 committed plans. Its behaviour is pinned
byte for byte by those fixtures and datasets, which gives a port an exact target.

## Decision

1. **The Java project stays authoritative and unchanged.** Nothing in `src/`,
   `tools/`, or the committed datasets is altered by the port; `java
   tools/Chronos.java verify` remains the project's verification.
2. **The port lives in `rust/`**, one Cargo package named `chronos`, a library
   plus a binary of the same name. Its modules mirror the Java packages (`core`,
   `simulation`, `network`, `consensus`, `experiment`, `visualization`, `chart`,
   `app`) with the same dependency rules.
3. **Rust standard library only**, as the Java side is JDK only: no crates.
   Determinism rules carry over unchanged: ticks ordered by `(time, insertion
   sequence)`, `SplitMix64` keyed streams, no wall clock, no hash-ordered
   iteration (`BTreeMap`/`BTreeSet`, never `HashMap`/`HashSet`, where order can
   reach output), no threads in simulation code.
4. **Done means parity.** A command is ported when `rust/target/release/chronos
   ARGS` prints exactly the bytes of the Java golden fixture `verify` checks for
   the same `ARGS`. The parity list is `rust/tests/parity.rs`; it grows with each
   milestone. Later milestones also require `report` to regenerate the committed
   datasets below their provenance lines.
5. **Tests are ported with the code**, as Rust unit tests next to each module,
   one Rust test per Java test case where the case still applies.
6. **Milestones, bottom-up, each finished and verified before the next:**
   - **R1:** `core`, `simulation` (scheduler, `SplitMix64`), and the `ordering` demo;
   - **R2:** `network` and the `flood` demos;
   - **R3:** Raft elections (`raft`);
   - **R4:** replication, recovery, partitions, clients;
   - **R5 onward:** the options of v1.1 to v1.28 in the order they were built;
   - then experiments, reports, and charts (a std-only PNG writer);
   - then the headless laboratory (scripts, the axis, run files).
7. **The Swing window has no std-only Rust equivalent.** Its port is decided when
   reached, in its own ADR; until then the laboratory is headless in Rust.

## Alternatives

- **Replace Java** (retire `src/`): rejected by the owner; it would also void the
  defense material and the course fit.
- **Port only the core:** offered and not chosen.
- **Use crates** (a GUI toolkit, `rand`, `serde`): rejected for the same reasons
  as the JDK-only rule. Third-party code would also make byte-exact parity
  depend on code outside the project.

## Consequences

- The port is weeks of work, done milestone by milestone, each commit focused.
- Parity with the fixtures is an exact, mechanical check, but it is evidence
  only for the runs the fixtures cover.
- The Rust code is AI-written like the Java code; the vault records it as such.
  It is not part of the defense material unless the owner says so.

## Validation

- `cargo test --release` in `rust/` (unit tests and the parity list).
- `java tools/Chronos.java verify` still passes, unchanged.
- Each milestone's journal records the parity list it reached.

## Relationships

[ADR-0001](0001-deterministic-event-loop.md) (the order),
[ADR-0005](0005-jdk-only-project.md) (JDK only, kept for Java),
[ADR-0007](0007-seeded-variability.md) (`SplitMix64`).

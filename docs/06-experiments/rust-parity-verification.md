---
title: "Rust parity verification report: the whole port at R28"
type: reference
status: verified
created: 2026-12-19
updated: 2026-12-19
tags: [chronos]
---

# Rust parity verification report: the whole port at R28

This report answers one question: does the Rust port in `rust/` behave as the
Java program does, command by command, at revision `f3f89e2`? It closes P0
"complete Rust parity with Java" of the startup roadmap
([CHRONOS_STARTUP_INTEGRATION.md](../../CHRONOS_STARTUP_INTEGRATION.md)).

It is an **implementation test**: two programs compared with each other and
with committed fixtures. It is not an experiment, and it proves nothing about
Raft. Finite seeded runs are evidence, not proof.

The milestone-by-milestone checks are in the R1–R28 journals and in the
[Java/Rust parity report](rust-parity-report.md) (R26–R28). This report re-runs
the whole set at one revision.

## What was compared

| Item | Count |
|---|---|
| Java commands in the usage text (with the default `flood`) | 28 |
| Of them with a Rust counterpart | 28 |
| Rust-only commands | 3: `charts`, `provenance`, `verify-evidence` (ADR-0042) |
| Lines of Java under `src/main`, for scale | 22,180 |
| Lines of Rust under `rust/src`, tests included | 53,263 |

One difference is deliberate and recorded:

- Without a display, Java's `lab` refuses to start. Rust's `lab` is a terminal
  laboratory, so it runs ([ADR-0044](../05-decisions/0044-rust-render-and-terminal-lab.md)).

Some outputs are Rust's own by design, and they are compared by content, not
by bytes:

- the PNG charts and `render` pictures (ADR-0042, ADR-0044);
- a report table's first line, which names the Rust build;
- a run file's provenance line and the seal over it (ADR-0043).

## Environment

- Linux 6.18, in the cloud session's container.
- Rust 1.97.0. The binary was built with `cargo build --release` from the
  committed tree; `provenance` reports `revision=f3f89e2…`, `tree=clean`,
  `sources=e23a9f88…`.
- Temurin JDK 25. `build/chronos.jar` was built by `java tools/Chronos.java
  verify` from the same tree.

## Checks and results

### 1. Every packaged-demo check of Java's `verify`, against both builds

`rust/tests/jdk/ParitySweep.java` (new) reads `verifyDemos()` from
`tools/Chronos.java` at run time. It compiles that list against a harness that
runs any executable. The list is never copied, so it cannot drift from
Java's.

```sh
java rust/tests/jdk/ParitySweep.java rust/target/release/chronos
java rust/tests/jdk/ParitySweep.java java -jar build/chronos.jar
```

| Executable | Checks | Same | Different |
|---|---|---|---|
| Rust binary | 87 | 87 | 0 |
| Java JAR | 87 | 87 | 0 |
| A script that prints `wrong` (negative control) | 87 | 0 | 87, exit 1 |

The 87 checks cover:

- every demo and its variants;
- `script` and `axis` on the four lab scripts;
- `experiment` and `timeline` on the 24 fixture plans;
- `axis-check`;
- the four `replay` cases, exit statuses 1 and 2 included.

Each command runs twice, and both outputs must equal the fixture.

### 2. The committed datasets

`report PLAN DIR` was run by Rust on all 47 plans in
`docs/06-experiments/data/`. Each table it wrote was compared with the
committed table, after the first line. The tables are `runs`, `summary`,
`timeline`, `timeline-summary`, and `series`. `verify-evidence` then checked
each output directory.

| Plans | Tables equal | Evidence manifests verified |
|---|---|---|
| 47 | all, in 47 of 47 plans | 47 of 47 |

### 3. The Rust test suite

`cargo test --release` in `rust/`:

- 547 unit tests, which include ports of Java's unit tests;
- 82 parity tests against the Java fixtures.

All pass. `cargo fmt --check` and `cargo clippy --release --all-targets -- -D
warnings` are clean.

### 4. The Java project

`java tools/Chronos.java verify` passes:

- 788 tests;
- the architecture rules;
- the documentation links;
- the packaged demos.

`git diff` shows no change under `src/`, `tools/`, `src/test/fixtures/`, or the
committed datasets since R1.

### 5. Earlier differential sweeps, not repeated here

Each milestone journal records its own sweeps:

- invalid command lines, compared by stdout, stderr, and exit status;
- option combinations beyond the fixtures;
- 400 random controller sequences (R28);
- cross-replay of run files written by each build (R27).

They were run on the code of their time. Historical results do not validate
changed code. The two checks above are the ones that ran at `f3f89e2`.

## Hosted CI

The two latest runs, of `f3f89e2` and `ba1f60c`, are marked failed. So are
the runs back to R26. In each, both jobs (`foundation` and `rust-port`) have
zero steps. The annotation reads: "The job was not started because recent
account payments have failed or your spending limit needs to be increased."

No test failed in CI, because no test ran. Only the owner can clear the
billing block. Until then, the evidence is the local checks above. They are
independent of each other:

- Java's own `verify`, on the JAR;
- the sweep, run on each build separately;
- the Rust suite.

## Limits

- **Pictures and charts are not compared by bytes.** Their data and layout
  match; their pixels are Rust's own.
- **The laboratory is compared through typed commands.** Swing's hover, zoom,
  and Play timer have no Rust counterpart.
- **Agreement is not correctness.** Two programs can share a bug. The Java
  program stays authoritative, and the invariant monitors are the check on
  Raft safety in the runs that were made.
- **This container is one platform.** Byte-identical output on other
  operating systems was not tested in this session.

## AI assistance

Claude wrote `ParitySweep.java` and this report, and ran every check above.

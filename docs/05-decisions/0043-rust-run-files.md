---
title: "ADR-0043 — Run files written and read by both builds (Rust port R27)"
type: adr
status: accepted
created: 2026-12-18
updated: 2026-12-18
tags: [chronos]
---

# ADR-0043 — Run files written and read by both builds (Rust port R27)

## Context

[ADR-0039](0039-replayable-runs-from-files.md) defines the `chronos-run/1` file:

- a run's setup, every call it made, its end, its draws per domain, and its
  trace (or the trace's SHA-256 alone);
- the SHA-256 of the whole file as its last line.

Three commands use it: `record`, `replay`, and `replay-check`. R27 ports them
to Rust ([ADR-0041](0041-rust-port.md)). The R26 brief asked for record,
replay, and replay-check right after R26.

The file's third line is its provenance, which records who wrote it:

```text
provenance revision=R source=S java=V
```

Java fills it from the JAR: the commit, the SHA-256 of its sources, and the
Java version. A Rust build has the same first two facts and no Java version.
The format has one schema (`chronos-run/1`), and the brief forbids changing
the Java project or its fixtures. So the question was what Rust writes in that
line, and whether each build should read the other's files.

## Decision

1. **The format is Java's, unchanged.**
   - The Rust reader and writer are a line-for-line port of `RunFile`:
     - the same field order;
     - the same refusals, with Java's line numbers and messages (out-of-range
       numbers included: "a number out of its field's range (integer
       overflow)");
     - the same re-formatting check, under which a file that reads but is not
       written as this build writes it is refused;
     - the same replay budget;
     - the same comparison of trace, end, events, and draws by domain.
   - A file Rust writes differs from Java's for the same run in two lines
     only: the provenance line and, since it covers the provenance line, the
     final SHA-256.
2. **Rust fills the provenance line with its own build.**
   - Rust writes:
     ```text
     revision=<full commit> source=<SHA-256 of the Rust sources> java=rust-<rustc release>
     ```
   - All three values come from `build.rs` ([ADR-0042](0042-rust-charts-and-provenance.md)).
   - `java=` keeps its name because the schema has that field. Its value starts
     with `rust-`, so nobody can read it as a Java version.
   - The line has no tree field. A build from a dirty tree writes the commit
     it started from, and the source digest is what tells it apart.
3. **Each build reads and replays the other's files.**
   - Neither reader checks the `java=` value.
   - `replay` reports such a file as written by another build, because the
     source digests differ: "written by another build (sources S, revision R)".
   - A match is decided by the replay alone: trace, end, events, and draws.
     The provenance line never decides it.
4. **`replay-check` reads back files with all-unknown provenance, as Java's
   does.**
   - These are the files it writes and reads back in memory. Their byte counts
     (`file_bytes`, `digest_bytes`) therefore match Java's.
   - The per-run measures table is byte-identical between the builds, so
     `replay-check PLAN` prints the same CSV.
   - `replay-check PLAN DIR` writes three tables, each headed by the Rust
     results line of ADR-0042:
     - `NAME-replay.csv`;
     - `NAME-replay-summary.csv`;
     - `NAME-replayed-runs.csv`.
     It also writes a `chronos-evidence/1` manifest, `NAME-replay-check-evidence.json`,
     whose invariants are marked `measured=false`.
   - `record` writes run files and no manifest. A run file already carries its
     own provenance and seal.
5. **What is not ported.**
   - The laboratory's `lab FILE.run` and `lab ... out=FILE` stay with the
     Swing window.
   - The Rust run file still ports the laboratory's own checks
     (`lab_script`, `lab_digest`): whether a file is one of the laboratory's
     runs, and whether its script replays to the recorded trace.

## Consequences

- A run recorded by either build replays in the other, so the port gains a
  differential test the fixtures alone did not give. The R27 journal records
  both directions on every file of several plans, with digests and with full
  traces.
- The four replay fixtures that Java's `verify` checks now pass in
  `rust/tests/parity.rs`:
  - two match their printed output byte for byte;
  - one exits 1 with its mismatch;
  - one is refused with exit 2.
- Java's `replay-check` summaries in `docs/06-experiments/data/exp-0043/`
  are reproduced by Rust's, below the first line.
- Some files are told apart only by their provenance line. A reader that
  wants the language must read the `java=` value.
- There is no signing. The final SHA-256 detects a changed file but proves
  nothing about who wrote it. Signing is AegisQ's separate, review-gated
  feature.

## Alternatives considered

- **A second schema, `chronos-run/1-rust`, with a `rust=` field.** Rejected:
  - Java could not read it without a change to the Java project, which the
    brief forbids;
  - cross-replay, the strongest test of the port, would be lost.
- **Rust writes Java's provenance values.** Rejected: the line would then say
  that a Java build wrote a file it did not write.
- **Rust refuses files with a non-Rust `java=` value.** Rejected: provenance
  describes a file; it should never decide whether the file replays.

## Related

- [ADR-0039](0039-replayable-runs-from-files.md)
- [ADR-0041](0041-rust-port.md)
- [ADR-0042](0042-rust-charts-and-provenance.md)
- [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md)
- [Rust parity report](../06-experiments/rust-parity-report.md)

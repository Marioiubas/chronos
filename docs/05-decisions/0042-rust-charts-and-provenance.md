---
title: "ADR-0042 — Deterministic charts and scientific provenance in the Rust port (R26)"
type: adr
status: accepted
created: 2026-12-18
updated: 2026-12-18
tags: [chronos]
---

# ADR-0042 — Deterministic charts and scientific provenance in the Rust port (R26)

## Context

[ADR-0041](0041-rust-port.md) left two commands unported. Both write files
whose first line is a provenance line naming the Java JAR:

- `report PLAN DIR` writes tables and PNG charts;
- `axis-check PLAN DIR` writes one table.

Java draws its charts with AWT ([ADR-0011](0011-experiment-runner.md),
[ADR-0014](0014-time-series-metrics.md)). Its PNG bytes depend on the JDK's
fonts, its antialiasing, and ImageIO's encoder. A standard-library Rust
program cannot reproduce them, and the owner's R26 brief does not ask it to.
It asks for four things:

- the same numbers as Java;
- charts that mean the same and are identical across Rust renders;
- provenance that names the build that produced a result;
- an evidence bundle that a later tool (ComputeMesh, CodeProof, Noetform
  Studio) can check without trusting the program that wrote it.

The brief also sets limits:

- no crates;
- the simulation independent of drawing, files, and the wall clock;
- no cryptographic signing inside Chronos;
- the Java project, its fixtures, and its datasets unchanged.

## Decision

1. **Tables are Java's, byte for byte, below the first line.**
   - `report` writes `NAME-runs.csv`, `NAME-summary.csv` and, for plans with
     series, `NAME-timeline.csv`, `NAME-timeline-summary.csv`, and
     `NAME-series.csv`.
   - `axis-check PLAN DIR` writes `NAME-axis.csv`.
   - The names, the printed `# wrote` lines, and the refusals are Java's,
     including the refusal, before anything runs, of a series plan with more
     than eight scenarios.
   - The first line names the Rust build in place of the JAR:
     `# chronos-results/1 experiment=E runs=N revision=R tree=T sources=D rust=V`.
     Parity is checked on everything below it.
2. **Charts are drawn by a new `chart` module with the standard library
   alone.**
   - It has parts for data, scale, palette, font, raster, bar, line, and PNG,
     and it sees nothing of Chronos but the error type and `core`'s
     two-decimal formatting.
   - It follows Java's semantics: the data and its validation messages, the
     nice axis bounds, the whisker ranges, the `(no data)` bars, labels
     wrapped at 16 characters after `-`, `:` or `/`, at most eight lines, and
     the chart sizes.
   - It does not follow Java's pixels. Java's PNGs stay what the Java
     command writes, and Rust's are not compared with them.
   - The version is `chronos-chart/1`. A change that alters any pixel must
     change it, and golden digests in `chart::golden_tests` enforce this.
3. **The font is a 5×9 bitmap drawn for Chronos**, `chronos-bitmap-5x9/1`.
   - It is embedded as text grids, and no host font is read. Bold is a
     one-pixel double strike, and titles are drawn at twice the size.
   - It covers printable ASCII plus `‰` and `…`. Any other character draws
     as a box.
   - It is project code under the project's terms; see
     [the chart font note](../02-architecture/chart-font.md).
4. **The PNG writer is minimal and checked.**
   - The image is 8-bit RGB, every row with filter 0.
   - The zlib stream is uncompressed: header `78 01`, stored DEFLATE blocks
     of at most 65,535 bytes, and Adler-32.
   - IDAT chunks are at most 1 MiB, each with its CRC-32.
   - Sizes use checked arithmetic, with at most 16,384 pixels a side and 64 Mi
     pixels.
   - Its strict decoder accepts only this form. It verifies the files and is
     not a general PNG reader.
   - Rendering involves no floating point a platform may round differently.
     Axis powers of ten come from parsing `1eN`, which is correctly rounded.
5. **Build provenance is fixed at compile time by `build.rs`.** The binary
   embeds:
   - the git revision, the tree state (`clean`, `dirty`, or `unknown`), and a
     SHA-256 over a versioned source manifest (`chronos-sources/1`: path,
     size, and digest of `Cargo.toml`, `Cargo.lock`, `build.rs`, `src/`, and
     `tests/`, in byte order, with `target/` and generated files outside it);
   - the cargo and rustc versions, the target and host, the profile, the
     optimization level, and debug;
   - the schema `chronos-build/1`.

   Nothing is derived at run time, so a binary keeps its identity whatever
   the working tree later becomes. Git's absence, a detached HEAD, and
   worktrees all give stated values, `unknown` where nothing can be known.
   `cargo` reruns `build.rs` when a source, the manifest, the git HEAD, the
   index, or the current ref changes, and on a new toolchain.
6. **SHA-256 is a standalone module** (`digest::sha256`), tested against the
   NIST vectors and cross-checked with `sha256sum`.
   - It identifies content and is not a security primitive: no keys, no
     MACs, no signatures.
   - It shares no code with any security component, and it is included by
     path in `build.rs` so the build and the program digest identically.
7. **Every writing command leaves one evidence manifest,
   `NAME-COMMAND-evidence.json`, schema `chronos-evidence/1`.**
   - **`identity`** is what the result logically depends on:
     - the command;
     - the plan's file name, size, SHA-256, and text;
     - every input's role, name, size, and digest: the lab scripts, and the
       tables `charts` reads;
     - the resolved plan: scenarios, seeds, conditions, clusters, charts,
       series, run count, and canonical text;
     - the randomness (`SplitMix64` keyed streams) and the scheduler's order.

     `identity_sha256` is its digest.
   - **`results`** holds:
     - the run counts: expected, completed, failed, and cancelled;
     - the invariant summary from the `violations` column;
     - the rendering configuration;
     - each artifact with its kind and the digest of its body below the
       provenance line;
     - for each chart, its derivation: the metric or series, the cluster and
       conditions, the count, and the table and table digest it was drawn
       from.

     `results_sha256` is its digest. The same plan and inputs give the same
     identity and results on any build.
   - **`build`** is the embedded provenance. **`files`** gives the size and
     SHA-256 of every file as written.
   - **`execution`** is volatile. It holds the executable's self-reported
     digest and a digest of identity, build, results, and executable. It
     records no time, host name, user, or absolute path. Plan and input names
     are file names only.
8. **Writes are transactional.**
   - Every file is written and synced into a staging directory.
   - The previous manifest is withdrawn. The files are then renamed into
     place, and the manifest last.
   - Any failure leaves no manifest, so an incomplete directory never
     verifies, and a leftover staging directory is reported.
   - Incomplete run counts are refused before writing.
9. **New commands, outside Java's usage text, which parity keeps identical:**
   - `charts PLAN TABLES DIR` draws the charts again from a report's summary
     and series tables without running a simulation, and gives the same bytes
     as `report`.
   - `verify-evidence PATH [release]` checks a manifest or a directory. Exit 0
     means verified, 1 failed, and 2 refused.
   - `provenance` prints the embedded build.
   - `provenance sources` prints the embedded source manifest.
   - `provenance check DIR` compares the embedded manifest with a source tree.
10. **What counts as release evidence.** `verify-evidence ... release` also
    requires:
    - a 40-hex revision and a `clean` tree;
    - a sources digest that matches its manifest;
    - no `unknown` field;
    - an executable digest.

    Self-reported values are not enough to release on. A release builds from
    an immutable snapshot (a tag or a clean clone) and records the
    executable's digest outside the program. Signing such a record belongs to
    AegisQ, a separate, review-gated feature. Chronos signs nothing.

## Alternatives

- **Byte-identical PNGs with Java:** this would need AWT's rasterizer and the
  host's fonts. It was rejected by the brief, and it could not be done with
  the standard library.
- **A compressed DEFLATE stream:** gives smaller files (the 1,100 × 560 charts
  are 1.8 MB stored). It was deferred because a stored stream is the smallest
  encoder to verify, and the size is fixed and known.
- **Revision and tree read at run time:** these would describe the checkout,
  not the binary. They were rejected.
- **A JSON or hashing crate:** rejected by ADR-0041's standard-library rule.
  The manifest's JSON subset has no floats and no duplicate keys, so its
  compact form is canonical.
- **Signing manifests:** out of scope by the brief. Verification checks
  internal consistency and recomputes digests. It does not authenticate an
  author.

## Consequences

- `report` and `axis-check PLAN DIR` are ported. The committed datasets are
  reproduced exactly below their provenance lines, while the provenance lines
  themselves differ from Java's by design.
- Rust's charts differ from Java's in look (a bitmap font, no antialiasing).
  They show the same values, ranges, and labels.
- A manifest can be checked by any tool that reads JSON and SHA-256. The
  identity, results, build, and execution sections are separate, so a
  scheduler (ComputeMesh) can deduplicate by identity. A prover (CodeProof)
  can bind a result to a revision, and a studio (Noetform) can show the
  derivation.
- A dirty or unknown build still writes and verifies evidence, but never as
  release evidence.

## Validation

See [the R26 journal](../07-journal/2026-12-18-r26-rust-charts-and-provenance.md)
and [the parity report](../06-experiments/rust-parity-report.md):

- the unit and parity tests;
- the 47 committed plans regenerated and compared;
- the JDK's ImageIO and `Inflater` decoding Rust's PNGs;
- i686 and aarch64 runs under qemu;
- the provenance checks on a scratch clone.

## Relationships

- Builds on [ADR-0041](0041-rust-port.md), [ADR-0011](0011-experiment-runner.md),
  [ADR-0014](0014-time-series-metrics.md), and
  [ADR-0037](0037-time-axis-in-the-laboratory.md).
- Java's provenance line is described in [provenance](../01-project/provenance.md).
- Supersedes nothing.

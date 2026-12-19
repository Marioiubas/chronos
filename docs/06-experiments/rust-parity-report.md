---
title: "Java/Rust parity report: datasets, charts, provenance, run files, and the laboratory (R26–R28)"
type: reference
status: verified
created: 2026-12-18
updated: 2026-12-19
tags: [chronos]
---

# Java/Rust parity report: datasets, charts, provenance, run files, and the laboratory (R26–R28)

What R26 checked about the Rust port's `report`, `axis-check PLAN DIR`, charts,
and evidence manifests ([ADR-0042](../05-decisions/0042-rust-charts-and-provenance.md)),
and what those checks do and do not show. The details of each run are in the
[R26 journal](../07-journal/2026-12-18-r26-rust-charts-and-provenance.md).

## Kinds of evidence

| Kind | Meaning here |
|---|---|
| Modeled behaviour | What the simulation's code does, for example Raft with PreVote. These checks say nothing about real networks or hardware. |
| Simulated results | The numbers in the tables: logical ticks and counts from seeded runs, not measured time. |
| Implementation tests | Unit and parity tests of the Rust code, and comparisons with the Java program's output. |
| Production observations | None. Chronos is a teaching simulator, not a deployed service. |

Each check below is an implementation test. It shows that two programs, or
two builds, agree on finite seeded runs. It does not show that either is
correct.

## Numerical parity with the committed datasets

The method:

1. Run the Rust binary as `report` on each of the 47 committed plans in
   [data](data/).
2. Compare every committed table (`runs`, `summary`, `timeline`,
   `timeline-summary`, `series`) byte for byte, below its first line.
3. Run `verify-evidence` on every directory the reports wrote.

The provenance line is excluded from the comparison by design: Java's names
the JAR, and Rust's names the Rust build.

**Result.** All **47 plans** gave **149 tables** and **162,152 data rows**, all
identical to the committed tables. The reports also wrote 379 charts, and all
47 manifests verified. The run took 120 seconds in total on 4 CPUs, three
plans at a time.

`axis-check` on `exp-0041.plan` with a directory wrote `exp-0041-axis.csv`.
Its 2,800 rows are identical to the committed table below its first line, and
the run took 2 minutes 47 seconds.

| Plan | Tables | Charts | Seconds |
|---|---|---|---|
| `exp-0002` | 2 | 3 | 0 |
| `exp-0011` | 2 | 3 | 0 |
| `exp-0013` | 2 | 3 | 0 |
| `exp-0014` | 2 | 3 | 0 |
| `exp-0015` | 2 | 4 | 0 |
| `exp-0016` | 2 | 2 | 0 |
| `exp-0017` | 4 | 4 | 0 |
| `exp-0018` | 4 | 10 | 1 |
| `exp-0019` | 5 | 20 | 2 |
| `exp-0020` | 2 | 3 | 0 |
| `exp-0021-long` | 5 | 12 | 1 |
| `exp-0021-short` | 5 | 8 | 1 |
| `exp-0022` | 2 | 2 | 1 |
| `exp-0023-base` | 5 | 5 | 2 |
| `exp-0023-checkquorum` | 5 | 5 | 2 |
| `exp-0024` | 5 | 30 | 2 |
| `exp-0025-addition` | 2 | 20 | 2 |
| `exp-0025-removal` | 5 | 6 | 1 |
| `exp-0026-pipeline` | 2 | 3 | 1 |
| `exp-0026-readers` | 2 | 2 | 0 |
| `exp-0027` | 2 | 9 | 5 |
| `exp-0028` | 2 | 0 | 2 |
| `exp-0029` | 5 | 10 | 2 |
| `exp-0030` | 2 | 2 | 0 |
| `exp-0031-readers` | 2 | 3 | 1 |
| `exp-0032-pipeline` | 2 | 3 | 2 |
| `exp-0033-drift` | 2 | 0 | 2 |
| `exp-0033-followers` | 2 | 0 | 3 |
| `exp-0034-bound` | 2 | 0 | 11 |
| `exp-0034-retries` | 2 | 0 | 13 |
| `exp-0035-dense` | 5 | 15 | 7 |
| `exp-0035-load` | 5 | 15 | 5 |
| `exp-0036-ahead` | 2 | 20 | 4 |
| `exp-0036-replace` | 5 | 8 | 1 |
| `exp-0037-base` | 5 | 5 | 2 |
| `exp-0037-checkquorum` | 5 | 5 | 3 |
| `exp-0037-down` | 5 | 5 | 3 |
| `exp-0037-leasevote` | 5 | 5 | 2 |
| `exp-0038-anchor` | 5 | 30 | 4 |
| `exp-0038-sizes` | 5 | 25 | 4 |
| `exp-0039-control` | 2 | 3 | 1 |
| `exp-0039-regions` | 2 | 9 | 4 |
| `exp-0040-read-back` | 2 | 9 | 13 |
| `exp-0041` | 2 | 1 | 2 |
| `exp-0042-control` | 2 | 1 | 1 |
| `exp-0042-cost` | 2 | 12 | 4 |
| `exp-0042-power` | 2 | 36 | 3 |

Some committed directories predate a table that `report` writes now (for
example `exp-0017` has no committed `timeline-summary`). Only committed tables
are compared, and every committed table was compared.

## Charts

Java's and Rust's PNG files are **not** compared byte for byte, and are not
expected to match: Java draws with AWT and the host's fonts, Rust with its own
rasterizer and bitmap font. The check is that both draw the same data:

- `report_tests` checks each bar's mean, low, and high, and each line's points,
  against the summary and series tables.
- It also checks the labels (`raft\njitter 0\nloss 0‰`, `(no data)`), the
  file names for clusters and drift, and the widths for many groups.
- Those cases follow Java's `ExperimentCommandsTest`.

**Decoding by an independent decoder.** The JDK decoded eight Rust PNGs: two
from the smoke plan, four from `exp-0017`, and the two golden charts. It used
its own `CRC32`, `Adler32`, `Inflater`, and `ImageIO`, which share no code with
the Rust decoder.

- Every chunk's CRC-32 and the stream's Adler-32 matched.
- Every row had filter 0.
- Every pixel ImageIO returned equals the inflated RGB.
- Each 1,100 × 560 chart spans two IDAT chunks and 29 stored blocks.

## Rendering across architectures

The same commit was built for three targets, and the smoke, `exp-0017`, and
`exp-0024` reports were compared with the x86_64 ones.

| Target | How it ran | Unit tests | Fixtures | PNGs identical to x86_64 | Table bodies identical |
|---|---|---|---|---|---|
| x86_64-unknown-linux-gnu | native | 503 | 77 parity tests | reference | reference |
| i686-unknown-linux-gnu | native (32-bit) | 503 | 77 parity tests | 36 of 36 | 12 of 12 |
| aarch64-unknown-linux-gnu | qemu-aarch64 user mode | 503 | 77 fixture comparisons run through qemu | 36 of 36 | 12 of 12 |

On aarch64 the parity tests start the binary directly. The container has no
binfmt handler for aarch64, so the same 77 fixture comparisons were run with
the binary under qemu instead.

The tables' provenance lines differed only in their `sources=` digest: the
x86_64 binary had been built before the last source edit. Both cross builds
gave the digest a clean clone of the same sources gives.

Not checked:

- real aarch64 or 32-bit hardware;
- Windows and macOS;
- big-endian targets.

The renderer uses integer arithmetic for pixels and correctly rounded parsing
for axis bounds, so no difference is expected there; none of it has been run.

## Provenance and identity

These were checked on a scratch clone with its own commits, never on the work
branch.

| Check | Result |
|---|---|
| A clean build names its commit | `revision` = the commit, `tree=clean` |
| A copy of that binary after a new commit on another branch | unchanged revision, tree, and sources |
| Rebuilt after the commit | the new revision and a new sources digest |
| An uncommitted edit | `tree=dirty` and a new sources digest |
| `provenance check` of the old binary against the edited tree | `changed src/lib.rs`, exit 1 |
| A build outside git | `revision=unknown`, `tree=unknown`, the same sources digest as the identical tree in git |
| `verify-evidence ... release` of a report from that build | refused: unknown revision, unknown tree (exit 1) |
| `verify-evidence ... release` of a report from the clean build | verified as release evidence (exit 0) |
| The same plan on two builds | the same `identity_sha256` and `results_sha256` |
| A changed plan, or a changed script that alters no result | a different `identity_sha256` |

The last two rows are unit tests (`identity_follows_plan_and_inputs_not_the_build`).
Tampering is covered by unit tests too. Each case below fails verification:

- a changed cell, pixel, or run count;
- a missing file;
- an edited plan inside the manifest;
- a malformed or foreign manifest;
- a missing manifest;
- a leftover staging directory.

A write that fails part way publishes no manifest.

## Run files (R27)

R27 ports `record`, `replay`, and `replay-check`
([ADR-0043](../05-decisions/0043-rust-run-files.md)). Details are in the
[R27 journal](../07-journal/2026-12-18-r27-rust-run-files.md).

| Check | Result |
|---|---|
| The four run files Java's `verify` replays | `lab-session.run` and `replicate-seed2.run` print their fixtures byte for byte (exit 0); `replicate-seed2-edited.run` exits 1 and `replicate-seed2-changed.run` exits 2, with Java's stdout and stderr |
| `replay-check PLAN DIR` on all 47 committed plans | every `NAME-replay-summary.csv` equals EXP-0043's in `data/exp-0043/` below the first line; every `NAME-replayed-runs.csv` equals the committed `NAME-runs.csv` below the first line |
| `replay-check PLAN` stdout, Java against Rust | byte-identical on the 24 fixture plans and on `exp-0011`, `exp-0013`, `exp-0024`, `exp-0038-*` |
| `record PLAN DIR trace=full` and `trace=digest`, Java against Rust, the same plans | every file pair equal except line 3 (provenance) and the last line (the SHA-256 over it) |
| Cross-replay of those directories | Java replays every Rust file and Rust every Java file, all matching, each reported as written by another build |
| `replay-check DIR`'s manifest | `verify-evidence` accepts it (3 files) |

A file's last line is a SHA-256 of its text. It detects a change; it does
not say who wrote the file, and nothing here signs one.

## The laboratory without Swing (R28)

R28 ports `render` and `lab`
([ADR-0044](../05-decisions/0044-rust-render-and-terminal-lab.md)). Details are in the
[R28 journal](../07-journal/2026-12-19-r28-rust-render-and-lab.md).

| Check | Result |
|---|---|
| Bad `lab` and `render` command lines, 23 cases | Java's first line and exit status, except headless `lab`, which Java refuses and Rust runs (deliberate) |
| Ten valid `lab` option sets | the same `# chronos-lab/1` header from Java's controller and Rust's `lab` |
| 400 seeded command sequences over 8 setups, Java's `LabController` against Rust's `lab` | 11,176 `state` lines and every final script identical, 0 differences |
| `render` on the 29 committed `.script` files | the same printed line; the JDK's `ImageIO` decodes every Rust PNG |
| A run saved by Rust's `lab ... out=FILE` | Java and Rust both replay it as a match; Rust's `lab FILE.run` reopens it |

The pictures show Java's layout and data in Rust's own pixels. They are not
compared byte for byte with Java's.

## Limits

- Release evidence needs the executable's digest recorded outside the
  program. `execution.executable_sha256` is self-reported. Nothing here signs
  anything; signing is AegisQ's, a separate, review-gated feature.
- SHA-256 here identifies content. It is not used for authentication.

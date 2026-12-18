---
title: "2026-12-18 — R26: deterministic charts and scientific provenance in Rust"
type: journal
status: verified
created: 2026-12-18
updated: 2026-12-18
tags: [chronos]
---

# 2026-12-18 — R26: deterministic charts and scientific provenance in Rust

## Intent

R26 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). The owner's brief
for it, "Deterministic Charts and Scientific Provenance", asked for:

- the two commands still refused, `report PLAN DIR` and `axis-check PLAN DIR`,
  with Java's tables;
- charts drawn with the standard library alone;
- provenance fixed when the binary is built;
- evidence manifests that a later tool can check.

The decisions are [ADR-0042](../05-decisions/0042-rust-charts-and-provenance.md).
The checks are summarized in the
[parity report](../06-experiments/rust-parity-report.md).

## Changes and rationale

- **SHA-256**, in the new `rust/src/digest/sha256.rs`. It is standalone, so
  that `build.rs` includes the same file, and it is documented as not a
  security primitive.
- **The source manifest**, in `rust/src/provenance/sources.rs`
  (`chronos-sources/1`):
  - It lists the path, size, and SHA-256 of every file under `Cargo.toml`,
    `Cargo.lock`, `build.rs`, `src/`, and `tests/`, in byte order.
  - It refuses symlinks and names that are not UTF-8 or contain a newline.
  - It can parse itself and list the files that differ.
- **`rust/build.rs`** embeds the build's provenance (`chronos-build/1`):
  - the git revision and tree state, read with `git` at build time, or
    `unknown`;
  - the sources digest and the source manifest;
  - cargo and rustc, the target, the host, the profile, the optimization
    level, and debug.

  It asks `cargo` to rerun it on any source change, and on a change to HEAD,
  the index, packed refs, or the current ref, in a worktree as well. The
  program never asks git anything at run time.
- **`rust/src/provenance/`**:
  - `BuildProvenance`: the embedded values, the provenance line, and the
    release problems;
  - the comparison of the embedded manifest with a tree;
  - the executable's self-reported digest.
- **The chart engine**, in the new `rust/src/chart/` (`chronos-chart/1`). It
  sees only `error` and `core`.
  - `data`: Java's bar and line data, with Java's checks and messages.
  - `scale`: nice axis bounds. Powers of ten come from parsing `1eN`, because
    multiplying by ten drifts beyond 10^22.
  - `palette`: Java's colors, the Okabe–Ito line colors, and dashes.
  - `font`: the bitmap font drawn for Chronos (see
    [the font note](../02-architecture/chart-font.md)).
  - `raster`: a bounded canvas, with lines and dashes that carry across
    segments, and discs and text.
  - `bar` and `line`: Java's layouts and geometry, with Java's tests ported.
    One addition: titles and subtitles too long for the chart end in `…`,
    where Java lets them run off the edge.
  - `png`: CRC-32, Adler-32, stored DEFLATE blocks, IDAT chunks of 1 MiB, and
    a strict decoder for checking.
- **`core::two_decimals`** moved from `experiment::table`, which re-exports
  it, so `chart` need not see `experiment`.
- **The evidence bundle**, in the new `rust/src/evidence/`:
  - `json`: a JSON subset with no floats and no duplicate keys, and a strict,
    bounded parser.
  - `bundle`: the manifest (`chronos-evidence/1`) and the transactional
    commit. Files are written and synced to a staging directory, the old
    manifest is withdrawn, the files are renamed into place, and the manifest
    is renamed last.
  - `verify`: checks every digest, size, and recomputed section, the plan's
    text against its digest, run counts, table rows, provenance lines, and
    PNG decoding. Release mode adds the rules of ADR-0042, item 10.
- **The commands** (`rust/src/app/report.rs`, `rust/src/main.rs`):
  - `report PLAN DIR` and `axis-check PLAN DIR` print Java's lines, then the
    manifest's.
  - New: `charts PLAN TABLES DIR`, `verify-evidence PATH [release]`, and
    `provenance [sources | check DIR]`.

  To read each input once and digest exactly what ran,
  `catalog::runner_and_inputs` reads each lab script and returns its text with
  the runner. `experiments::open` gives the plan's text with its resolution,
  and `axis_check::table_of` takes scripts already read.
  `ResultTable::from_csv` reads a table back for `charts`.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux x86_64, 4 CPUs:

- **`cargo test --release` in `rust/`:**
  - **503 unit tests, 50 of them new:**
    - SHA-256 against the NIST vectors and lengths 55, 56, and 64 (checked
      with `sha256sum`);
    - the source manifest, and provenance;
    - JSON;
    - PNG: the exact bytes of a 1 × 1 image, every block and chunk boundary,
      every flipped byte refused, and truncation;
    - scales, the font, and the raster;
    - Java's `BarChartTest` and `LineChartTest`;
    - two golden digests of fixed charts, and rendering twice;
    - nine `report_tests`, which follow Java's `ExperimentCommandsTest` and
      add tampering, failed writes, identity, and release.
  - **77 parity tests.** The two refusals of R25 became three tests:
    - `report` reproduces the committed `exp-0002` and `exp-0017` tables and
      verifies its manifest;
    - its argument refusal is Java's;
    - `axis-check PLAN DIR` writes the fixture table below its provenance
      line.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported,
  after three fixes: `is_multiple_of`, a NaN-safe comparison, and a needless
  `format!`.
- **`cargo fmt --check`:** clean.
- **All 47 committed plans** through `report`:
  - 149 tables and 162,152 rows, identical below the first line;
  - 379 charts, and 47 manifests verified;
  - 120 s in total.

  `axis-check exp-0041.plan DIR`: 2,800 rows, identical. See the
  [parity report](../06-experiments/rust-parity-report.md).
- **The JDK decoding Rust's PNGs:** eight files went through `CRC32`,
  `Adler32`, `Inflater`, and `ImageIO`, using
  `java rust/tests/jdk/PngCheck.java FILES`. Every checksum, filter byte, and
  pixel agrees.
- **Other architectures:**
  - **i686:** native 32-bit. All 503 unit tests and 77 parity tests pass.
  - **aarch64:** under `qemu-aarch64`. All 503 unit tests pass, and the 77
    fixture comparisons pass when run through qemu. The parity test binary
    could not start the aarch64 binary itself, because there is no binfmt
    handler.
  - On both, the reports of three plans (36 PNGs, 12 tables) are identical to
    x86_64's below the provenance line.
- **Provenance on a scratch clone:**
  - A copied binary keeps its revision after a new commit on another branch.
  - A rebuild names the new commit.
  - An edit gives `tree=dirty` and a new digest, and the old binary's
    `provenance check` names `src/lib.rs` (exit 1).
  - A build outside git says `unknown` and is refused as release evidence.
  - A clean build's report verifies as release evidence.
- **Mutation probes:** in a scratch copy, each change was made and then the
  code restored. The unmutated copy fails no test.

  | Mutation | Failing tests |
  |---|---|
  | The CRC-32 polynomial off by one bit | 3 |
  | The Adler-32 modulus 65,519 | 2 |
  | `verify-evidence` skips the file digests | 1 |
  | The old manifest not withdrawn before the files move | 1 |
  | Axis steps of 1 and 5 only | 4 |
  | Titles not fitted to the chart | 1 |

- **`java tools/Chronos.java verify`:** passed: 788 Java tests, the architecture rules, 204 Markdown files with 2,225 links, and the packaged demos. Nothing under `src/` or
  `tools/` changed.

### After the commit

The binary was rebuilt at the clean commit `5833529`.

- `provenance` reported `revision=58335293…`, `tree=clean`, and
  `sources=1ba82709…`.
- Its `report` of `exp-0011.plan` was checked with `verify-evidence …
  release` and verified as release evidence (5 files, exit 0).

This shows only that the program accepts its own clean build. Real release
evidence also needs the executable's digest recorded outside the program
(ADR-0042, item 10).

## Limitations

- **Chart bytes are Rust's, not Java's.** Charts are deterministic for the
  Rust engine version and checked by golden digests. They are not compared
  with Java's PNGs, which depend on AWT and the host's fonts.
- **Rust's PNGs are uncompressed**, 1.8 MB for a default chart.
- **The executable's digest in a manifest is self-reported.** Release
  evidence needs that digest recorded outside the program, from a build of an
  immutable snapshot. Chronos signs nothing; signing belongs to AegisQ, a
  separate, review-gated feature.
- **Not tested on:** real aarch64 or 32-bit hardware, Windows, macOS, or
  big-endian targets.
- **Still not ported:** `record`, `replay`, `replay-check` (next, ADR-0039),
  `render`, and `lab`.
- **Finite seeded runs are evidence, not proof.** Matching Java's numbers
  shows that the port computes what the Java program computes on these runs.
  It does not show that either program is correct.

## AI assistance

Claude wrote the code, the font, the tests, ADR-0042, and this entry, and ran
the checks above. The owner set R26's scope in the brief and authorized
continuing the R series without asking before each milestone.

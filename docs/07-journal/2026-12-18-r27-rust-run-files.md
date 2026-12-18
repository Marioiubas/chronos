---
title: "2026-12-18 — R27: run files in Rust"
type: journal
status: verified
created: 2026-12-18
updated: 2026-12-18
tags: [chronos]
---

# 2026-12-18 — R27: run files in Rust

## Intent

R27 continues the R series that the owner authorized without asking before
each milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). The R26 brief
named this milestone's three commands, all from
[ADR-0039](../05-decisions/0039-replayable-runs-from-files.md):

- `record` writes a run as a `chronos-run/1` file;
- `replay` rebuilds the run from that file's data alone and compares;
- `replay-check` measures [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md)
  for every run of a plan.

The one new decision, what Rust writes in the file's provenance line and
whether the two builds read each other's files, is
[ADR-0043](../05-decisions/0043-rust-run-files.md).

## Changes and rationale

- **`ClusterSetup`** (`rust/src/consensus/setup.rs`) is a port of Java's
  `ClusterSetup`.
  - It holds the nodes, links, configuration, conditions, clients with their
    operations and policies, and spares, with Java's checks.
  - `RaftCluster` captures it before the start. `RaftCluster::of` builds a
    cluster from it.
  - The laboratory's `cluster()` now goes through it, as Java's does.
- **`ClientPolicy::new`** builds a policy from every field, through the same
  checks as the `with` methods. The run-file reader needs it.
- **`Control` gains `Clone` and `PartialEq`.** An input's body is shared
  through `Rc`, so `Clone` is written by hand.
- **`rust/src/app/run_file.rs`** is a line-for-line port of `RunFile`.
  - Writing: the setup lines, the controls, end, draws, and the trace or its
    digest, then the seal.
  - Reading: the seal is checked first, and the file must re-format to its
    own text. Every refusal has Java's line number and message, including
    Java's `NumberFormatException` text and "a number out of its field's
    range (integer overflow)".
  - Replaying: from the data alone, with the budget `max(1, events)`. The
    control replay, "at their ticks", gives each control at the tick it takes
    effect.
  - Comparing: the trace, then end and events, then draws by domain.
  - The laboratory's checks, `lab_script` and `lab_digest`, are ported too.
  - A Rust build writes `java=rust-RELEASE` (ADR-0043).
- **`rust/src/app/run_commands.rs`** ports `RunCommands`.
  - `record` checks what it can before anything runs: a script given
    `scenario=` or `seed=`, an unreadable input, a choice that matches no run.
  - `replay` handles a file or a directory, with exit status 0, 1, or 2.
  - `replay-check`: the 15 measures, eight one-byte corruptions per run from
    `SplitMix64` stream 39, the given-ahead count, and the group summary.
- **`rust/src/app/report.rs`**: `replay-check PLAN DIR` writes three tables
  under the Rust results line, and a `chronos-evidence/1` manifest with three
  new kinds.
- **`rust/src/main.rs`**: the three commands, with Java's argument parsing,
  usage messages, and refusals at selection time.
  - `replay` parses its files before anything runs, so a changed or
    unrunnable file exits 2.
- **Tests.**
  - 15 unit tests port `RunFileTest`. Java's unknown message body becomes
    `TimeoutNow`, a body with no line, and one new test covers the Rust
    provenance.
  - 6 unit tests port `RunCommandsTest`. `theLaboratoryOpensAndSavesRunFiles`
    is left out because it drives the Swing controller.
  - 2 parity tests:
    - the four replay fixtures Java's `verify` checks;
    - the command-line refusals and `trace=` choices of
      `commandLinesAreCheckedBeforeAnythingRuns`.

## Verification

All of these ran on Linux 6.18.44, x86_64, with Rust 1.97.0 and Temurin
25.0.5.1, from the working tree on top of `98c5dd6`.

- **The four replay fixtures.** `lab-session.run` and `replicate-seed2.run`
  print `lab-session-replay.txt` and `replicate-seed2-replay.txt` byte for
  byte. `replicate-seed2-edited.run` exits 1 and `replicate-seed2-changed.run`
  exits 2, with stdout and stderr identical to Java's.
- **`replay-check PLAN DIR` on all 47 committed plans.** Every
  `NAME-replay-summary.csv` equals EXP-0043's committed summary below the
  first line. Every `NAME-replayed-runs.csv` equals the committed
  `NAME-runs.csv` below the first line. The slowest plan,
  `exp-0034-retries`, took 390 s with four plans in parallel on four CPUs.
- **Java against Rust, the same plans.** The plans were the 24 fixture plans,
  `exp-0011`, `exp-0013`, `exp-0024`, and `exp-0038-*`.
  - Both builds ran `record PLAN DIR trace=full` and `trace=digest`.
  - Every pair of files is equal except line 3 (provenance) and the last
    line (the seal over it): 8,202 runs over 29 plans, in each form.
    `exp-0024` alone has 1,500 runs, and each `exp-0038` plan 3,000.
  - Java's `replay` matched every Rust directory, and Rust's every Java one.
  - `replay-check PLAN` printed identical stdout in both.
- **`record SCRIPT`**, on `elections-long-checkquorum.script`, gives files
  that differ only in lines 3 and the last, and each build replays the
  other's.
- **`replay-check DIR`'s manifest**, on the smoke fixture, is accepted by
  `verify-evidence` (3 files).
- **Mutation probes**, each run against the whole suite: see
  [Mutation probes](#mutation-probes).
- `cargo fmt` and `cargo clippy --release --all-targets -D warnings` are
  clean. For the whole test suite and Java's `verify`, see
  [Final checks](#final-checks).

### Mutation probes

Each probe changed one line in a copy of the tree, then ran the whole suite
(unmutated: 524 unit tests and 79 parity tests pass).

| Mutation | Failing tests |
|---|---|
| A replay that stopped can still match | 1 |
| A replay ignores end, events, and draws | 1 |
| The replay budget is unbounded | 1 |
| One tick ahead never counts as given ahead | 2 |
| Two ticks ahead does not count as given ahead | 1 |

The first try at the budget probe wrote `u64::MAX / 2` into an `i64`
argument. It did not compile, and the script counted that as no failing
test. With `i64::MAX / 2` it fails one test. The probe script's
"0 failing tests" therefore means either "survived" or "did not build", and
needs checking.

### Final checks

- `cargo test --release` in `rust/`: 524 unit tests and 79 parity tests
  pass. Before R27 there were 503 and 77.
- `java tools/Chronos.java verify`: 788 Java tests pass, the architecture
  rules hold, 206 Markdown files and their links check, the packaged demos
  match their fixtures, and the run ends with "complete JDK-only
  verification".
- `git status` shows no change under `src/` or `tools/`. The Java project,
  its fixtures, and the committed datasets are unchanged.

### At the clean commit

The binary was built from the committed tree, `e9c2d20`, with `tree=clean`
and sources `5657f2ba…`. It then ran `replay-check exp-0011.plan DIR`:

- the summary equals EXP-0043's below the first line;
- `verify-evidence DIR release` accepted the manifest as release evidence
  (3 files, exit 0).

This shows only that the program accepts its own clean build. Real release
evidence also needs the executable's digest recorded outside the program
([ADR-0042](../05-decisions/0042-rust-charts-and-provenance.md), item 10).

## Limitations

- **Not ported:** `lab FILE.run` and `lab ... out=FILE`, which open and save
  run files in the Swing window, and `render`. Both draw with Swing.
- **The seal is a SHA-256, not a signature.** It shows that a file changed,
  not who wrote it. Signing is AegisQ's separate, review-gated feature.
- **A dirty build's run file names the commit it started from.** Only the
  source digest tells it apart from a clean build.
- **Finite seeded runs are evidence, not proof.** These checks show that two
  programs agree on these runs. They do not show that either is correct.

## AI assistance

Claude wrote the code, the tests, ADR-0043, and this entry, and ran the
checks above. The owner asked for R27 ("continue with R27") and authorized
continuing the R series without asking before each milestone.

[Journal template](../90-templates/journal-template.md) ·
[Current handoff](../99-claude/session-handoff.md)

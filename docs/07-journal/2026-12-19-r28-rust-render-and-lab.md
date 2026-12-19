---
title: "2026-12-19 — R28: render and a terminal laboratory in Rust"
type: journal
status: verified
created: 2026-12-19
updated: 2026-12-19
tags: [chronos]
---

# 2026-12-19 — R28: render and a terminal laboratory in Rust

## Intent

R28 ports the last two Java commands, `render FILE PNG` and `lab`, both built
on Swing. The owner said "yes" to starting it and authorized continuing the R
series without asking before each milestone
([ADR-0041](../05-decisions/0041-rust-port.md)).

The standard library has no window toolkit. The decision on what to build
instead is [ADR-0044](../05-decisions/0044-rust-render-and-terminal-lab.md):

- the window's controller is ported whole;
- `render` paints Java's panel with the port's own pixels;
- `lab` becomes a laboratory of typed commands that needs no display.

## Changes and rationale

- **`rust/src/lab/controller.rs`** now holds all of Java's `LabController`:
  - selection: a click, and an extending click that toggles;
  - every `can_*` check and every control, with Java's messages in Java's
    order of checks;
  - Save run, through a saver closure, as Java's takes a function.

  `controller_tests.rs` ports the ten `LabControllerTest` cases and adds one
  for Save run and the clock control.
- **`rust/src/picture/`** is a new module. It draws what `LabPanel.snapshot`
  paints, at Java's sizes, colors, and texts:
  - the toolbar;
  - the cluster ring, its links, messages, clients, and legend;
  - the inspector;
  - the time axis;
  - the newest events and the message line.

  The drawing is exact. The ring's sine and cosine come from a Taylor series,
  so one build paints the same bytes on every host. A test holds the
  picture's SHA-256 for `lab-session.script`. Five tests in all.

  It uses only `lab`, `chart`, `core`, and `error`.
- **The bitmap font gains `·`** (U+00B7) for the inspector's
  "log 5 · commit 5". No chart uses it
  ([chart font](../02-architecture/chart-font.md)).
- **`rust/src/app/lab.rs`** gains `render_png` and `controller_for`. As in
  Java, `render` replays the script and selects the leader before drawing.
- **`rust/src/app/lab_terminal.rs`** is the terminal laboratory.
  - Java's `labOptions`, `labSetup`, and `labStart`, with each check in
    Java's order.
  - `FILE.run`, with Java's check that the file's script replays to its
    recorded trace.
  - `out=FILE` for `save`.
  - The commands ADR-0044 lists. Each prints the view as text afterwards.
  - The terminal leaves Play out of its controls line, since it has no Play
    timer; `step N` takes its place.

  `lab_terminal_tests.rs` has seven tests, two of them ports of `RunLabTest`'s
  cases.
- **`rust/src/main.rs`** dispatches `render` and `lab`.
- **`rust/tests/parity.rs`** gains three tests:
  - Java's refusals of bad command lines;
  - `render`'s printed line and a picture that decodes;
  - `lab` driven through a pipe.

## Verification

Run on Linux with Rust 1.97.0 and Temurin JDK 25, against `build/chronos.jar`
built from the same tree.

- **Option refusals.** 23 bad `lab` and `render` command lines give Java's
  first line and exit status in Rust. The one deliberate difference is
  headless `lab`: Java refuses with "No display is available…" (exit 2), and
  Rust runs.
- **Setups.** Ten valid option sets give the same `# chronos-lab/1` header
  from Java's `labController` (through a scratch driver, `LabHeader.java`) and
  from Rust's `lab`.
- **Controller differential.** A scratch driver over Java's public
  `ChronosApplication.labController` (`LabDrive.java`) and Rust's `lab` took
  the same random command sequences: 400 seeded sequences over 8 setups.
  - Commands: select, extend, crash, recover, partition, heal, transfer,
    auto, send, clock, add, remove, step, rewind, goto, reset.
  - The two programs gave 11,176 identical `state` lines and identical final
    scripts. There were 0 differences.
- **Render sweep.** Java and Rust printed the same line for each of the 29
  committed `.script` files. The JDK's `ImageIO` (`PngCheck.java`) decoded all
  29 Rust pictures.

  Side by side, the Rust and Java pictures of `lab-session.script`,
  `exp-0041-clients`, and `lab-membership` show the same layout and data. The
  toolkits and fonts differ.
- **Run files.** A run saved by Rust's `lab ... out=FILE` replays as a match
  in both Java and Rust. Rust's `lab FILE.run` reopens it. A changed file is
  refused with Java's message.
- **Mutation probes** (scratch script `mut28.sh`): nine one-line mutations,
  each in a copy of the tree.

  | Mutation | Failing tests |
  |---|---|
  | a client can crash | 1 |
  | partition allows the whole cluster | 2 |
  | an extending click never removes | 2 |
  | `lab` ignores `maxsessions=` | 1 |
  | faded colors by half instead of three fifths | 1 |
  | the ring starts at the right | 2 |
  | `render` forgets to select the leader | 1 |
  | `lab` skips the FIFO check | 0, equivalent |
  | Remove's server check dropped | 0, equivalent |

  The two equivalent mutations:
  - Without the FIFO check, the next step's `checked()` refuses with the same
    message.
  - `outside_membership` already checks that the node is a server.
- **Rust checks.** In `rust/`, `cargo fmt --check` and `cargo clippy
  --release --all-targets -- -D warnings` are clean. `cargo test --release`
  passes 547 unit tests and 82 parity tests; before R28 there were 524 and
  79.
- **Java checks.** `java tools/Chronos.java verify` passes:
  - 788 Java tests;
  - the architecture rules;
  - the Markdown files and their links;
  - the packaged demos against their fixtures.

  It ends with "complete JDK-only verification". After the last edits to the
  docs, `check-docs` passed again: 208 Markdown files, 2272 links.
- **The Java project is unchanged.** `git status` shows no change under `src/`
  or `tools/`. Fixtures and committed datasets are untouched.

### At the clean commit

The binary was built from the committed tree, `ba1f60c`, with `tree=clean`
and sources `e23a9f88…`. Its `render` of `lab-session.script` wrote a PNG
whose SHA-256 is the test's golden digest, `35dc4ee2…`.

## Limitations

- **Not a window.** The terminal laboratory has no Play timer, hover readout,
  or zoom. `png FILE.png` draws the whole window when a picture is wanted.
- **The picture's bytes are Rust's.** It shows Java's layout and data, not
  Swing's pixels. Its digest fixes the Rust drawing only.
- **The differential covers what the drivers can type.** Hover, zoom, and
  the Script tab's live view were not compared.
- **Finite seeded runs are evidence, not proof.**

## AI assistance

Claude wrote the code, the tests, ADR-0044, and this entry, and ran the
checks above. The owner asked for R28 ("yes") and authorized continuing the R
series without asking before each milestone.

[Journal template](../90-templates/journal-template.md) ·
[Current handoff](../99-claude/session-handoff.md)

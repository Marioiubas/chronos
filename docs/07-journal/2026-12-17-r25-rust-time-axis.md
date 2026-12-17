---
title: "2026-12-17 — R25: the time axis in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R25: the time axis in Rust

## Intent

R25 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). R24 ported lab
scripts and the headless session without the laboratory's read model. R25
ports that read model and what is built on it:

- the views the window draws
  ([ADR-0010](../05-decisions/0010-swing-laboratory.md));
- the time axis ([ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md));
- the time-axis part of the window's controller, without Swing;
- the `axis` and `axis-check` commands.

## Changes and rationale

- **Views**, in the new `rust/src/lab/view.rs`: the port of Java's
  `ClusterView`, `NodeView`, `ClientView`, `EntryView`, and `MessageView`.
  - A node's status merges its role with its crash state, as Java's does. A
    crashed node shows no lease.
  - The messages in flight are the sent messages not yet delivered or
    dropped, with their progress along the link. Each is named by Java's simple
    class name, and `AppendEntries+N` when it carries entries.
  - The view keeps the last 200 trace lines and, since ADR-0026, the
    committed membership.
- **The time axis**, in the new `rust/src/lab/axis.rs`: the port of Java's
  `TimeAxis`.
  - It is built from the trace and the actions alone: one lane per server
    with its spans of status and term, a lane per client, the cuts, the
    actions, and a mark for each note of nine kinds.
  - The marks' texts are Java's, including the refusal reasons as Java's enum
    names (`NOT_LEADER`).
  - `describe` gives the window's one-line readout of a tick; `format` gives
    the `axis` command's text.
- **The session**, in `rust/src/lab/session.rs`, gains Java's `follow`,
  `rewoundTo`, `script`, `failed`, and `view`. `replay` now follows its script
  from tick 0, as Java's does.
- **The controller**, in the new `rust/src/lab/controller.rs`: what Java's
  `ui.LabController` does with the time axis, without Swing and without its
  selection buttons. It can go to a tick, keeping the run ahead after a
  click back, step along that run, rewind, reset, and open a recorded run at
  tick 0. A refused control becomes the message, as in Java.
  - **One difference from Java.** Java's controller holds the very session it
    is given and may move it. Rust's can instead borrow one, which it never
    moves: the first change that would move it replays the session's script
    into a session of its own. By determinism that is the same run. The axis
    check relies on the run never moving, and Java's check states the same.
- **The commands**, in `rust/src/app/lab.rs`, the new
  `rust/src/app/axis_check.rs`, and `rust/src/main.rs`:
  - `axis SCRIPT` prints the script's run on its time axis.
  - `axis-check PLAN` runs each run of a plan of lab scripts one tick at a
    time. It counts where the axis differs from the view at every tick, and
    one tick late as a control. It compares the run with its replay in one
    jump, and clicks back and forth through the run with the controller. One
    row per run, without provenance.
  - `axis-check PLAN DIR` writes the same table with Java's provenance line,
    which names the JAR's revision and source digest. Rust has no counterpart
    for that yet, so the form is refused as unported (status 2). It is refused
    only after the plan is read and checked, so a plan Java refuses is still
    refused with Java's message.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixtures:** the four `axis` fixtures (`lab-session`, `lab-clients`,
  `lab-membership`, `lab-auto-transfer`) and the `axis-check` fixture are
  identical.
- **The committed dataset:** `axis-check` on `exp-0041.plan` gave its 2,800
  rows equal to the committed `exp-0041-axis.csv` once its provenance line is
  removed. Rust took 2 minutes 44 seconds: like Java, it builds a full view at
  every tick.
- **`cargo test --release` in `rust/`:** 453 unit tests, 16 of them new, and 76
  parity tests, 2 of them new (the axis fixtures with the axis check, and the
  refusal of `axis-check PLAN DIR`).
  - From Java's `ClusterViewTest`: statuses, committed entries, messages in
    flight and their progress, the partition side and recent events.
  - From Java's `TimeAxisTest`: the axis agrees with the view at every tick of
    the four fixtures; marks, spans, cuts, and the readout of the fixtures;
    regions in lane names; invalid ticks and traces.
  - From Java's `AxisCheckTest`: the lab-session measures counted by hand,
    the return ticks, the comparison counting each difference it is shown, a
    jump that leads elsewhere, and returns that lead elsewhere.
  - Two controller tests: a click back keeps the run ahead and stepping
    follows it; refusals become the message, and rewind and reset drop the
    recording.
  - A new test that a crashed leader's view shows no lease. It was added
    because the mutation below survived without it.
- **Mutation probes:** in a scratch copy with the fixtures linked in, each
  change was made and then the code restored. The unmutated copy fails no
  test.

  | Mutation | Failing tests |
  |---|---|
  | A span ends one tick late | 4 |
  | A membership mark's text changed | 1 |
  | A click back keeps no recording | 4 |
  | A crashed node's view keeps its lease | 0, then 1 with the new test |

- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** 282 lines, no mismatches; see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff25.sh` ran the committed binary against `build/chronos.jar` (Temurin
25.0.5.1). Result: **282 lines compared, 0 mismatches**. Each line compares
stdout, stderr, and the exit code. The first run stopped at the session's
30-minute limit for background commands, while Java was on the larger dataset
plans, so the sweep ran again in two parts.

- **Part one, 270 lines:**
  - `axis` on R24's 194 generated scripts, the four fixtures, and the 22
    committed scripts. These cover every header field, malformed scripts,
    runtime refusals, clients, spares, and regions: 220 lines.
  - `axis` with no file, two files, a missing file, and a directory: 4 lines.
  - `axis-check` on R24's 38 generated plans and the fixture plan: 39 lines.
    The plans that also name a demo are refused before anything runs.
  - `axis-check PLAN DIR` on five plans that Java refuses: 5 lines. Each is
    refused with Java's message, before Rust reaches its unported refusal.
  - `axis-check` with no plan and with three arguments: 2 lines.
- **Part two, 12 lines:** `axis-check` on the twelve committed dataset plans
  that name lab scripts, three at a time. All are identical, 16,950 CSV rows
  in all. The largest is `exp-0035-load`, with 4,000 runs.

## Limitations

- `axis-check PLAN DIR` and `report` are refused as unported. Both need a
  decision on provenance for Rust's output, and `report` also needs one on its
  PNG charts.
- The controller has the time-axis controls only. The selection buttons
  (crash, recover, partition, send, transfer, membership, clock) are the
  Swing window's, which stays Java's. The session's controls they call are
  ported.
- `record`, `replay`, `replay-check`, `render`, and `lab` are not ported.
- Finite seeded runs are evidence, not proof. Matching Java's output shows that
  the port behaves as the Java program does on these runs. It does not show
  that either program is correct.

## AI assistance

Claude ported the code and tests, ran the checks above, and wrote this entry.
The owner authorized continuing the R series without asking before each
milestone.

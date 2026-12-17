---
title: "2026-12-17 — R24: lab scripts in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R24: lab scripts in Rust

## Intent

R24 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). R23 ported
`experiment` and `timeline` but refused plans that name lab scripts. R24 ports
what those plans need:

- the `chronos-lab/1` script format
  ([ADR-0010](../05-decisions/0010-swing-laboratory.md)), with every header
  field later versions added and v1.15's membership controls
  ([ADR-0026](../05-decisions/0026-lab-membership-controls.md));
- the laboratory's headless session, which replays a script;
- the `script` command;
- `scenario script:FILE` in plans, under `experiment` and `timeline`.

The window, its read model (the cluster and node views), and the time axis
([ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md)) are left for
R25. The session here has no views; it drives the cluster and records actions.

## Changes and rationale

- **Java's string rules**, in the new `rust/src/lab/text.rs`. A script is read
  the way Java reads it, so the same text is refused or accepted:
  - `split(" ")` drops trailing empty fields, while `split(" ", n)` keeps them;
  - `lines()` breaks at `\n`, `\r`, and `\r\n`;
  - `strip` and `isBlank` follow `Character.isWhitespace`, not Rust's
    Unicode whitespace.
- **The setup**, in the new `rust/src/lab/setup.rs`: `LabSetup`, with Java's
  checks in Java's order. It builds the cluster with its spares and clients,
  gives each client Java's policy (exactly once, the election timeout as its
  retry timeout, the window, FIFO order, what it has seen, a session when
  there is an expiry, reads at its home server), and places the servers in
  regions.
- **Scripts**, in the new `rust/src/lab/script.rs`: `LabAction` and
  `LabScript`.
  - The header is written with the optional fields in Java's order and read
    in any order, with Java's refusals and line numbers: a repeated or
    unknown field, `on`/`off` values, the drift and disk rules, regions that
    do not fit the servers, and `RaftConfig`'s checks applied one step at a
    time as Java's `with` calls do.
  - Actions keep Java's constructors' checks: a partition side sorted and
    distinct, a command without surrounding whitespace, a clock rate from 1
    to 4000.
  - `minimum_nodes` gives the fewest servers the actions name, for cluster
    lines ([ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md)).
- **The session**, in the new `rust/src/lab/session.rs`: `LabSession` replays
  a script tick by tick. Each control runs at the current tick and is recorded
  only when it succeeds. A failed control gives Java's error: crashing a
  server that is down, recovering one that is up, healing without a
  partition, a read handed to a server, a client asked to crash or transfer.
- **Files**, in the new `rust/src/app/files.rs`: Java's three messages for a
  file that cannot be read, and the resolution of a script's name beside the
  plan that names it, as Java's `Path.resolveSibling` does.
- **The `script` command**, in the new `rust/src/app/lab.rs` and
  `rust/src/main.rs`: it prints the replayed trace under the `lab-script`
  scenario name, then a `# lab` line with the actions, the leaders, whether
  the cluster converged, and the invariant checks.
- **Script scenarios in plans**, in `rust/src/app/catalog.rs`: each
  `script:FILE` is read beside the plan, sized by its own header or by a
  cluster line, and refused as Java refuses it: on a cluster smaller than its
  actions need, with clients or spares on another shape, with regions under a
  latency, or with a session bound when no client registers.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixtures:** the four `script` fixtures (`lab-session`, `lab-clients`,
  `lab-membership`, `lab-auto-transfer`) and the four fixtures of plans that
  name lab scripts are identical:
  - `experiment-smoke`;
  - `experiment-smoke-timeline`;
  - `experiment-clusters`;
  - `experiment-latency`.
- **The committed datasets:** the twelve plans in `docs/06-experiments/data/`
  that name lab scripts gave the same output from Rust and the jar, under both
  commands.
- **`cargo test --release` in `rust/`:** 437 unit tests, 16 of them new, and 74
  parity tests, 2 of them new (the script fixtures and the plans with scripts;
  the old refusal test was removed).
  - Six unit tests come from Java's `LabScriptTest`: every action written and
    read back, the header's fields and refusals, drift, blank and comment
    lines, malformed scripts with line numbers, and inconsistent scripts.
  - Seven come from Java's `LabSessionTest`, for what does not need the views:
    controls recorded at the current tick, invalid controls not recorded,
    replay through the text format, step size not changing the run, a
    transfer and an automatic transfer replayed, and actions at tick 0.
  - Two test the string rules, and one the resolution of a script beside its
    plan.
- **Mutation probes:** in a scratch copy with the fixtures linked in, each
  change was made and then the code restored. The unmutated copy fails no
  test.

  | Mutation | Failing tests |
  |---|---|
  | Actions out of tick order accepted | 1 |
  | `minimum_nodes` one too low | 1 |
  | A heal without a partition accepted | 1 |

- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** 328 lines, no mismatches; see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff24.sh` ran the binary built from the committed source against
`build/chronos.jar` (Temurin 25.0.5.1). Result: **328 lines compared, 0
mismatches**. Each line compares stdout, stderr, and the exit code. A run
failure counts as the same when Java's first stderr line is
`Exception in thread "main" java.lang.<Name>Exception: ` followed by exactly
Rust's message, since Java adds a stack trace.

The lines cover:

- **Generated scripts:** 194 under `script`. Of these, 91 ran, 30 failed at
  run time, and 73 were refused while reading. They cover:
  - every optional header field alone and in combinations, with bad values,
    repeats, `off` and `0` forms, and fields that need others;
  - reordered, malformed, and out-of-range headers;
  - every action, malformed actions, unknown nodes, ticks out of order, the
    end line, ticks at the edge of `long`, and CRLF line ends;
  - runtime refusals: a second crash, recovering a server that is up, healing
    without a partition, a read handed to a server, a repeated client command,
    a client asked to crash, transfer, or change its clock;
  - clients with every read mode, windows, FIFO order, what clients have seen,
    and regions;
  - membership changes with spares, with and without clients and snapshots;
  - the standard script under PreVote and CheckQuorum, drift and a lease, a
    disk with torn writes, chunked snapshots, and seeded loss.
- **The committed scripts:** the four fixtures and the 22 scripts in
  `docs/06-experiments/data/`: 26 lines.
- **Argument and file errors:** no file, two files, a missing file, and a
  directory: 4 lines.
- **Plans with lab scripts:** 38 generated plans, under both commands: 76
  lines. Each of the four fixture scripts runs alone, on cluster lines of
  five and seven servers, on three servers, with a latency, with regions, with
  an expiry and session bound, with a snapshot threshold, and with the `clients`,
  `reads`, `transfers`, `membership`, and `sessions` metrics groups. Six more plans name a missing script, a script in a
  missing folder, a path through `..`, an empty name, a malformed script, and
  the same script twice.
- **The committed datasets:** the twelve plans with lab scripts, under both
  commands: 24 lines.
- **The fixtures:** the four `verify` fixtures of plans with lab scripts: 4
  lines.

As a check on the harness, a wrapper that changed the binary's output was run
through the first 20 script lines; all 20 were reported as mismatches.

## Limitations

- The laboratory's read model, its time axis, `axis`, and `axis-check` are not
  ported yet (R25), nor is the Swing window, which has no Rust counterpart in
  the standard library.
- `report` is still refused as unported, pending a decision on its PNG charts.
- `render`, `lab`, `record`, `replay`, and `replay-check` are not ported.
- Finite seeded runs are evidence, not proof. Matching Java's output shows that
  the port behaves as the Java program does on these runs. It does not show
  that either program is correct.

## AI assistance

Claude ported the code and tests, ran the checks above, and wrote this entry.
The owner authorized continuing the R series without asking before each
milestone.

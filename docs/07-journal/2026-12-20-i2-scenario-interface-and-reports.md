---
title: "2026-12-20 — I2: a scenario file and JSON trace and invariant reports"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — I2: a scenario file and JSON trace and invariant reports

## Intent

The owner asked: "Start I2". I2 is the second IntelligenceOS milestone of
[ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md). It gives
other tools a way to:

- name one Raft run in JSON;
- read its trace as JSON;
- read which invariants held, without parsing Chronos's own text formats.

The decision is
[ADR-0046](../05-decisions/0046-scenario-interface-and-reports.md), written
before the code.

## Changes and rationale

- **`rust/src/scenario/`** (new module):
  - `file.rs` reads `chronos-scenario/1`. Its keys are fixed; anything else is
    refused, including another model (ComputeMesh is I3's). It translates the
    file into a one-run plan and parses that with the existing plan parser, so
    every value is checked by the plan's code with the plan's messages. The
    cluster stays in the plan's cluster-line grammar, so there is no second
    schema for the same twenty options.
  - `trace_json.rs` writes `chronos-trace-json/1`: a header, then one object per
    event. Each object has typed fields, the body or note text with its kind,
    and the exact `chronos-trace/4` line.
  - `report.rs` writes `chronos-invariants/1`:
    - 19 invariant families, each checking what the trace gives it to examine;
    - 40 rules that classify Java's violation messages into those families;
    - each check's status: `pass`, `fail`, or `not_exercised`;
    - an `unclassified` check that fails for a message no rule knows.

    The checks and their messages are unchanged.
- **`rust/src/app/scenario_run.rs`** adds `scenario FILE DIR`. It runs the one
  run through the same code as `record`, then writes four files as one evidence
  bundle: the run file with its trace, the JSON trace, the invariant report,
  and the manifest. It exits 0 when every invariant held, 1 when one was
  violated, and 2 for a refused input.
- **`verify-evidence`** now checks three more artifact kinds:
  - `run-file`: its seal, and a provenance line that names the manifest's build;
  - `trace-json-lines`: every line parses, the header's event count holds, and
    `seq` follows on;
  - `invariant-report`: the verdict agrees with the report's own violations and
    with the manifest.

  A run file's result digest leaves out the two lines that name the build. That
  keeps a bundle's `results_sha256` independent of the build, as a table's is.
- **`rust/scenarios/`** holds two example files:
  - `prevote-lossy.json` passes;
  - `power-later-torn.json` is an EXP-0042 run that violates one leadership per
    term by design.
- **Docs:**
  - the [ADR-0046](../05-decisions/0046-scenario-interface-and-reports.md) row in
    the [decisions index](../05-decisions/index.md);
  - the Rust README;
  - status, handoff, and backlog;
  - the milestone row of `CHRONOS_STARTUP_INTEGRATION.md`.

Nothing in Java, the fixtures, or the committed datasets changed. Java's usage
text, which Rust copies byte for byte, does not list `scenario`; the command is
Rust's own.

## Verification

Run on Linux 6.18.44, Rust 1.97.0 (release profile), and Temurin 25. The build
is at `657ac0a` plus this change, with Rust sources
`c0ff7aa063f58126e778acb53b18cb06e38f6cd1cb78a3dfa10ca251c821707a`.

- **`cargo test --release`: 561 unit tests and 82 parity tests pass.** That is
  14 new unit tests:
  - every rule has an example;
  - each example matches exactly its rule;
  - rule ids are unique and every family has a rule;
  - the tick and node are parsed from the prefix;
  - unclassified messages fail the report;
  - an empty trace gives `not_exercised` checks;
  - the scenario file's thirteen refusals;
  - whole runs: the same scenario gives the same bytes twice, and its run file
    replays;
  - each JSON line's `line` equals the text trace's line;
  - a bundle verifies, and a violating scenario exits 1;
  - a changed file of each kind fails `verify-evidence`, even with its manifest
    digest updated;
  - a `script:` scenario records its script's digest and its lab run replays;
  - a missing script or an unknown scenario is refused before anything runs.
- **`cargo fmt` and `cargo clippy --release --all-targets`:** clean.
- **`java rust/tests/jdk/ParitySweep.java rust/target/release/chronos`:**
  `checks=87 failures=0`. The Java-checked commands are unchanged.
- **Cross-check against the committed datasets.** Four datasets have runs with
  violations: EXP-0028, EXP-0033 (both plans), and EXP-0042 power. A scratch
  script wrote a scenario file for each of those runs (1,134 runs) and for a
  random tenth as many clean ones, 1,244 runs in all, and ran `scenario` on
  each.
  - Every report's violation count equals the dataset's `violations` column.
  - Every exit status matched: 1 with violations, 0 without.
  - No message was unclassified.

  The rules seen were:

  | Rule | Count |
  |---|---|
  | `different-entry-applied` | 1,670 |
  | `linearizable-read-stale` | 1,571 |
  | `applied-not-on-majority` | 334 |
  | `applied-missing-from-leader` | 334 |
  | `second-leader` | 260 |
  | `leadership-resumed` | 65 |

  The run took 43 s.
- **Both example scenarios** verify with `verify-evidence`. Their
  `results_sha256` equals that of compact single-line copies of the same
  scenarios: the results depend on the run, not on how its file is laid out.
- **`report` on `exp-0042-control.plan`** still verifies under the extended
  verifier.
- **`java tools/Chronos.java verify`:** passes: 788 tests, the architecture
  rules, 215 Markdown files with 2,319 local links, and the packaged demos
  against their fixtures.

## Limitations

- Every output is a simulated result about one finite seeded run of the
  educational Raft: evidence, not a proof, and no measurement of any real system.
- A family is `not_exercised` when the trace gave it nothing to examine. Its
  `observations` count what it could examine, not the number of checks it ran.
- The rules match message templates. A new kind of violation message makes
  runs report an `unclassified` failure until a rule is added. That is
  deliberate, but it is a maintenance cost.
- Fault schedules enter only through `script:` lab scripts. Generated schedules
  are I5's.
- Hosted CI is still blocked by the account's billing; every check above ran in
  this container.

## Next

I3: the ComputeMesh 1.2.1 model, with its eleven invariants and faults, as the
second `model` of `chronos-scenario/1`. It needs its own ADR first.

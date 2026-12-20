---
title: "ADR-0046 — A versioned scenario file and machine-readable trace and invariant reports (I2)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0046 — A versioned scenario file and machine-readable trace and invariant reports (I2)

## Context

[ADR-0045](0045-intelligenceos-reliability-engine.md) set milestone I2: a versioned
scenario interface (`chronos-scenario/1`), plus JSON trace and invariant reports for
the Raft scenarios. Other tools (ComputeMesh, CodeProof, a later Reliability Studio)
must be able to do three things without parsing Chronos's own text formats:

- ask for one run;
- read what happened in it;
- read which safety properties held.

What already exists in the Rust port:

- **Plans** (`chronos-experiment/1`) name scenarios, seeds, conditions, and cluster
  lines. Their parser holds every rule and message for those values.
- **Run files** (`chronos-run/1`, [ADR-0043](0043-rust-run-files.md)) replay a run
  from its data alone.
- **The `chronos-trace/4` text trace** is pinned byte for byte by Java's fixtures.
- **The invariant checks** (`consensus::invariants`, `RaftCluster::violations`)
  return Java's free-text messages. Java's tests and fixtures depend on those
  messages, so they cannot change.
- **Evidence bundles** (`chronos-evidence/1`, [ADR-0042](0042-rust-charts-and-provenance.md))
  are written transactionally and checked by `verify-evidence`.

## Decision

### The scenario file: `chronos-scenario/1`, JSON

A scenario file is one JSON object. Its keys are fixed; any other key is refused.

| Key | Required | Meaning |
|---|---|---|
| `schema` | yes | exactly `chronos-scenario/1` |
| `name` | yes | the run's name, `[a-z0-9]+(-[a-z0-9]+)*` as a plan's |
| `model` | yes | `raft`; the ComputeMesh model is I3's and is refused until it exists |
| `scenario` | yes | a catalog scenario (as `experiment` knows it) or `script:FILE`, a lab script beside the scenario file |
| `seed` | yes | a non-negative integer |
| `conditions` | yes | an object with the integers `jitter` and `loss`, and optionally `drift` |
| `cluster` | no | a plan's cluster line as text (`nodes=5 timeout=20-40 heartbeat=12 …`), or `null` |
| `description` | no | free text, recorded and otherwise ignored |

The file is translated into a one-run plan and parsed by the plan parser. Every
value is therefore validated by the same code, with the same messages, as a plan's.
The cluster stays in the plan grammar on purpose: ADR-0015 to ADR-0038 define
about twenty options for it, and a second JSON grammar for the same values would
be a competing schema. Fault schedules come in through `script:` lab scripts for
now; generated fault schedules are I5's.

The JSON reader is the evidence module's existing one: integers only, no duplicate
keys, bounded depth and size.

### The command: `scenario FILE DIR`

`scenario FILE DIR` runs the one run and writes an evidence bundle into `DIR`.

The bundle holds four files:

- `NAME.run`: the `chronos-run/1` file with its full trace. `replay` checks it
  like any other run file.
- `NAME-trace.jsonl`: `chronos-trace-json/1`, described below.
- `NAME-invariants.json`: `chronos-invariants/1`, described below.
- `NAME-scenario-evidence.json`: the `chronos-evidence/1` manifest. Its identity
  holds the scenario file's text and digest and each script's digest. Its results
  hold the invariant verdict.

The command exits with:

- 0 when every invariant held;
- 1 when the files were written but an invariant was violated;
- 2 when the input was refused and nothing ran.

### The trace as JSON lines: `chronos-trace-json/1`

The first line is a header object. It holds the schema, the trace schema it
mirrors (`chronos-trace/4`), the run's name, seed, and number of events, and the
SHA-256 of the `chronos-trace/4` text (the run file's trace digest). The header
also names the evidence class, `simulated result`.

Each later line is one trace event, in trace order. It holds:

- `seq`, the event's position from 0;
- `tick`, the logical tick;
- `event`: `SENT`, `DELIVERED`, `DROPPED`, `TIMER`, `NOTE`, `CRASH`, `RECOVER`,
  `PARTITION`, `HEAL`, `CLOCK`, or `INPUT`;
- typed fields for that event: message id, `from` and `to`, `node`, timer,
  drop reason, partition sides, clock rate, whether an input was delivered;
- the body or note as text, with its `kind`: the type name before the first `[`
  (`AppendEntries`, `EntryApplied`, `RaftState`, and so on);
- `line`, the event's exact `chronos-trace/4` line.

Every value is a string or an integer, so each line prints one way. The canonical
line keeps the JSON tied to the format the fixtures pin: a reader can check one
against the other.

### The invariant report: `chronos-invariants/1`

The report names the run (name, model, scenario, seed), the evidence class
`simulated result`, and the trace digest. It gives a `verdict`: `pass` when there
are no violations, `fail` otherwise. It lists one check per invariant family; each
check has:

- an `id` and a `title`;
- a `status`;
- `observations`: how many trace items the check could examine;
- `observed_from`: the kinds of note it counts;
- its violations: each with the tick and node when the message names them, a
  `rule` id, and Java's message unchanged.

A check's status is:

- `fail` when it has a violation;
- `pass` when it has none and examined at least one item;
- `not_exercised` when it had nothing to examine: no reads, say, in a run without
  readers.

So a run never shows a vacuous pass as a pass.

There are 19 families:

- election safety, election quorum, term monotonicity, one vote per term, one
  leadership per term, pre-vote;
- transfers;
- apply order, state-machine safety;
- client requests (at most once, in order), sessions;
- snapshots, reads, configuration changes;
- log matching, committed durability, leader completeness, equal state machines;
- halts.

Violations are classified by matching Java's message templates: a table of about
40 rules, each with an example message in the unit tests. The checks and their
messages are not changed. The classification is a layer on top of them.

A message that matches no rule is not dropped. It goes to an `unclassified` check
that fails, so a new kind of violation can never pass silently.

The report also states its limits:

- one finite seeded run is evidence, not proof;
- the checks see only what the trace and the servers' final logs and states record;
- the educational Raft is not a production service.

### `verify-evidence` learns the three new kinds

- **`run-file`**: the seal must hold, and the provenance line must name the
  manifest's build. Its result digest leaves out that line and the seal, so the
  results stay independent of the build, as a table's do below its provenance
  line.
- **`trace-json-lines`**: every line must parse, the header's schema and event
  count must match, and each event's `seq` must follow from 0.
- **`invariant-report`**: it must parse with its schema, and its verdict must
  agree with its violations and with the manifest.

## Alternatives considered

- **Scenario files in the plan's text grammar.** Rejected: the brief asks for an
  interface other tools can produce, and JSON is what they emit. The plan grammar
  survives inside the `cluster` field, so there is still one grammar for
  clusters.
- **A JSON object for every cluster option.** Rejected for now: it duplicates
  twenty documented options and their checks. A later version can add typed fields
  if a consumer needs them, as `chronos-scenario/2`.
- **Rewording the invariant messages into codes inside the checks.** Rejected:
  the messages are Java's, pinned by Java's tests and the parity fixtures, and the
  Java project stays unchanged.
- **Exit 0 whenever files are written.** Rejected: a caller such as CI or a fault
  benchmark needs to tell a violated invariant from a clean run without parsing
  JSON. Some scenarios are expected to violate (`power-loss writes persist=later`
  loses commits by design), so the caller decides what 1 means for it.

## Consequences

- Other tools can drive and read a Raft run with JSON alone. Chronos stays
  standard-library only, and nothing in it connects to them.
- Java has no `scenario` command; this is a Rust addition under ADR-0045. The
  Java-checked commands are unchanged, and the parity sweep still covers them.
- A new kind of invariant message must get a rule, or its runs report an
  `unclassified` failure. That is deliberate.
- I3 adds the `computemesh-1.2.1` model to the same file; I4 maps
  `chronos-invariants/1` into CodeProof acceptance reports; I5 generates fault
  schedules that the scenario file can name.

## Evidence

- Unit tests:
  - every rule with an example message, and each example matching exactly one rule;
  - the scenario file's refusals;
  - the JSON shapes;
  - determinism: the same scenario written twice gives identical bytes;
  - the new kinds in `verify-evidence`, including tampering.
- The verification is recorded in the [I2 journal](../07-journal/2026-12-20-i2-scenario-interface-and-reports.md).

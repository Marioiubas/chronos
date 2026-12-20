---
title: "ADR-0050 — The Reliability Studio specification and Chronos evidence as IntelligenceOS envelopes"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0050 — The Reliability Studio specification and Chronos evidence as IntelligenceOS envelopes

## Context

I6 is the last milestone of
[ADR-0045](0045-intelligenceos-reliability-engine.md): "the Reliability Studio
specification over I2's reports". The Studio is IntelligenceOS's, so this
decision first inspected IntelligenceOS, read-only, at
`cc06e28f1fc6f5f0f4f87f2bedb70ef25d19914f14fb518b625caaef8ed860c7` (2026-12-17).
What it found:

- **IntelligenceOS already has an evidence interface.** `docs/INTEGRATION_SPEC.md`
  defines the evidence envelope v1 (`schemas/evidence-envelope.v1.schema.json`):
  `source`, `subject`, `kind`, `status` (`pass`, `fail`, `inconclusive`,
  `info`), `title`, and a free `detail`. Unknown top-level fields are refused.
  `intelos ingest envelope FILE` appends one to a hash-chained ledger, and a
  record is unique on its source, subject, kind, and the SHA-256 of the raw
  bytes. Its spec recommends this mode ("A") for every new source.
- **Its status rules are the never-fake-a-pass rule:** a run that did not
  finish, or whose integrity check failed or was skipped, is at best
  `inconclusive`; a finite test set is a `pass` only against a stated
  threshold, with `n` reported; coverage gaps are `inconclusive`; `info` is
  ignored by posture and gates.
- **`detail.binds`** makes a record stale (`inconclusive`) when a bound git
  `commit` is no longer `HEAD` of `repo`, or a bound file's SHA-256 changed.
- **The Studio** (`frontend/apps/studio`, Next.js) reads the ledger through
  `intelos` (its control API or a CLI bridge). A capability register
  (`src/lib/services/capabilities.ts`) gives every feature a maturity: `live`,
  `bridge`, `experimental`, `design-only`, or `review-gated`. Its rule: no
  capability shows simulated success in live mode; an unavailable one says why
  and which command would produce the data.
- **Chronos is already named** in the brand registry as the engine of
  "Rehearsal", maturity `research`: "Deterministic failure simulation; a model
  of infrastructure, not production proof". The register's `Engine` type has no
  Chronos entry yet.
- **`context2.md`** (IntelligenceOS's portfolio context) proposes logical
  `SimulationScenario` and `SimulationEvidence` contracts ("never present as
  live telemetry") and asks that existing formats be reused, not competing
  schemas invented for each adapter. It lists the Rehearsal views: scenario
  editor, cluster topology, event timeline, failure injection, invariant
  evidence, replay, "clearly label simulated vs observed data".

Chronos is not allowed to change IntelligenceOS ([ADR-0045](0045-intelligenceos-reliability-engine.md),
the integration document §7). A specification alone would leave the data path
unbuilt and untested.

## Decision

### 1. Chronos writes IntelligenceOS evidence envelopes v1

`chronos envelope MANIFEST|DIR OUT [bind=REPO]` reads every evidence bundle the
path names, refuses any that does not pass `verify-evidence`, and writes one
envelope per bundle as `OUT/NAME-COMMAND-envelope.json`. No new top-level
format is invented: the envelope is IntelligenceOS's, and Chronos's part is the
`detail`, versioned as `"spec": "chronos.simulation-evidence/1"` (the
integration spec's `detail.spec` convention).

| Bundle | `kind` | `subject` | `status` |
|---|---|---|---|
| `scenario` | `simulation_run` | `simulation:MODEL/NAME` | from the invariants, below |
| `explore` | `simulation_exploration` | `simulation:MODEL/SPACE` | `info` |
| `minimize` | `simulation_minimization` | `simulation:MODEL/NAME` | `info` |

- **`source` is `chronos`.** The subject starts with `simulation:` so that a
  gate written for a deployed system (`computemesh/...`) can never be met by a
  simulation, and a reader sees at once that it is about a model.
- **A run's status** follows IntelligenceOS's rules:
  - `fail` when an invariant failed (a found counterexample of the model);
  - `pass` when the invariants passed and at least one was exercised; it is a
    pass against the stated threshold of zero violations in one seeded run,
    with `n = 1` in `detail.threshold`;
  - `inconclusive` when no invariant was exercised (a coverage gap);
  - a `pass` from a build whose tree was dirty or whose revision is unknown is
    `inconclusive`, because the run cannot be rebuilt from a revision; the
    title says so.

  Hypotheses (I3) never change the status, as in Chronos; they are listed in
  `detail` and counted in the title.
- **Explorations and minimizations are `info`.** A benchmark is meant to find
  failures, and gating belongs to contracts (ADR-0048, ADR-0049); posture and
  gates ignore `info`. Their counts are in the title and `detail`.
- **`detail` carries `SimulationEvidence`'s minimum information:**
  `evidence_class` (`simulated result`), the model and its source revision,
  the scenario's or space's file name and SHA-256, the seed or seed range, the
  time unit (logical ticks), the invariant summary with the failing checks,
  the bundle's manifest, identity, and results SHA-256, the trace's SHA-256 and
  event count, the replay command, the build's revision, tree, and sources
  digest, and `limitations`. An exploration adds its explored bounds and cells.
- **No timestamp.** The envelope is deterministic: the same bundle gives the
  same bytes, so ingesting it twice appends nothing (IntelligenceOS's
  idempotency). The ledger's own `recorded_at` says when it was ingested.
- **`bind=REPO`** adds `detail.binds`: `git` with `REPO` made absolute and the
  build's revision, and `files` with the manifest's absolute path and SHA-256.
  A new commit in the Chronos checkout, or an edited bundle, then makes the
  record stale. `bind=` is refused for a build with a dirty tree or an unknown
  revision. Without it, no path of this machine is written.
- **Nothing is ingested by Chronos.** Chronos writes files; an operator runs
  `intelos ingest envelope FILE` in their workspace. Chronos opens no sockets
  and calls no IntelligenceOS command.
- **Not converted:** contracts (CodeProof gates them, ADR-0048), plans,
  `report` directories, and run files on their own.

### 2. The Reliability Studio specification

[RELIABILITY_STUDIO_SPEC.md](../../RELIABILITY_STUDIO_SPEC.md) specifies the
Rehearsal views for the Studio's maintainers. It is a specification: no Studio
code is written here. It fixes:

- **The views:** evidence (ledger records of source `chronos`), scenario,
  topology, time axis, faults, invariant results, exploration tables,
  minimizations, and replay; each with the Chronos file and fields it reads.
- **The data path:** envelopes in the ledger for the verdicts, and the bundle's
  files, named and digested in each envelope, for the detail. A view checks a
  file's SHA-256 against the envelope before drawing it.
- **Maturity:** a proposed `chronos` engine in the register, every Rehearsal
  capability `bridge` or `design-only`, never `live` (Chronos has no service),
  and the brand's `research` label kept.
- **Labels that cannot be removed:** "Simulated result: a model, not
  production", logical ticks never drawn as clock time, and a hypothesis never
  drawn as an invariant.
- **What the Studio must not do:** run simulations against real systems, show
  simulated results among live telemetry or in posture as observed health, or
  offer a "fix" or "approve" action on a simulation record.

### 3. Evidence

[EXP-0047](../06-experiments/EXP-0047-intelligenceos-envelopes.md) builds
`intelos` at the inspected revision locally, ingests Chronos's envelopes into a
scratch workspace, and checks posture, gates, idempotency, staleness, and
refusals.

## Alternatives considered

- **A Chronos-specific Studio schema** (a `chronos-studio/1` read model). It
  would compete with the envelope IntelligenceOS already defines and gates on.
  Rejected (`context2.md` §12).
- **Ingesting into IntelligenceOS from Chronos** (running `intelos` or calling
  its control API). That writes into another system's ledger, and the API is a
  network service. The operator ingests. Rejected.
- **Map an exploration's found runs to `fail`.** A positive benchmark would
  then fail posture by design. The counts stay in `info`; a failure that
  should gate becomes a contract. Rejected.
- **`pass` without a threshold, or from a dirty tree.** Both break the
  never-fake-a-pass rule. Rejected.
- **A timestamp in `detail`.** It would make every envelope unique, so the
  ledger would record the same deterministic evidence again on each ingest.
  Rejected.
- **Changing the Studio's register or pages from here.** IntelligenceOS is
  not changed from Chronos. The specification proposes; its maintainers decide.

## Consequences

- Chronos's verdicts reach the IntelligenceOS ledger, posture, and gates
  through the interface IntelligenceOS already maintains, with no change to it.
- A change to the envelope v1 or its status rules in IntelligenceOS needs a
  matching change here; EXP-0047 names the revision it was checked against.
- The Studio views remain unbuilt until IntelligenceOS's maintainers take the
  specification up.
- **Found by EXP-0047:** IntelligenceOS's posture includes every non-`info`
  record, so a simulation that fails by design makes a workspace's posture
  FAIL. The subject prefix keeps simulations from meeting other sources'
  requirements, but not out of the overall verdict. Designed counterexamples
  belong in contracts (`expect=detected`) or in a workspace kept for
  simulations; a source filter in posture is a question for IntelligenceOS.
- IntelligenceOS's well-known source list has no `chronos`; the envelope
  accepts any valid name, so nothing there needs to change for ingest.
- **Followed by [ADR-0051](0051-shared-simulation-evidence-contract.md)
  (2026-12-20):** the owner answered the open questions. The envelope's
  canonical definition is the shared contract
  `chronos.simulation-evidence/1` in IntelligenceOS's `contracts/`, pinned by
  digest, with Chronos as semantic owner. A posture correction that puts
  contract-valid simulation records in their own group is proposed there as a
  draft pull request, not merged.

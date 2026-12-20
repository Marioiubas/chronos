# Reliability Studio (Rehearsal): a specification over Chronos's evidence

**Status:** specification, IntelligenceOS milestone I6 of Chronos
([ADR-0050](docs/05-decisions/0050-reliability-studio-and-envelopes.md)). Nothing
in this document is implemented in the Studio. It is a proposal to the
maintainers of IntelligenceOS, who decide whether and how to build it.

**Read against:** IntelligenceOS at
`cc06e28f1fc6f5f0f4f87f2bedb70ef25d19914f14fb518b625caaef8ed860c7` (read-only,
2026-12-17): `docs/INTEGRATION_SPEC.md`, `schemas/evidence-envelope.v1.schema.json`,
`frontend/docs/ROUTE_MAP.md`, `frontend/docs/BACKEND_INTEGRATION_MATRIX.md`,
`frontend/apps/studio/src/lib/services/capabilities.ts`, and `context2.md` §11,
§12, and §17. Chronos at the revision of this file's commit.

**Maturity:** Rehearsal is `research` in IntelligenceOS's brand registry
("Deterministic failure simulation; a model of infrastructure, not production
proof"). This specification keeps it there. Nothing here is a platform feature,
a production observation, or a measurement of hardware.

---

## 1. Rules every view keeps

These rules come from IntelligenceOS's own ("no capability shows simulated
success in live mode", the never-fake-a-pass rule) and from Chronos's evidence
classes (ADR-0045). A view that cannot keep them is not built.

1. **Every Rehearsal surface carries the label** "Simulated result: a model, not
   production", visibly, on the page and in any export or screenshot. It cannot
   be dismissed.
2. **Time is logical ticks.** Axes read "tick", never seconds, dates, or clock
   time. A ComputeMesh run's identity says "1 tick = 250 ms of simulated time":
   the view may show that sentence, never a converted duration as if measured.
3. **Simulation records never mix with live telemetry.** They are not drawn on
   `/infrastructure`'s worker or job panels, and the Overview's posture shows
   them only as their own group, "Simulations (source chronos)", never as the
   health of a deployed system. Their subjects start with `simulation:`.
4. **An invariant is not a hypothesis.** Invariants decide a run's status;
   hypotheses (ComputeMesh H1–H4) are claims about the modeled code and are
   reported only. They are drawn in separate lists, and a failed hypothesis
   never colors a run as failed.
5. **`info` is not a verdict.** Explorations and minimizations are `info`: their
   counts are shown, never as pass or fail badges.
6. **Integrity before drawing.** A file is drawn only after its SHA-256 matches
   the digest its envelope or manifest names. A mismatch shows the file as
   unavailable, with both digests, and draws nothing from it.
7. **The Studio runs nothing.** It does not start simulations, does not run
   them against real systems, and offers no "fix", "approve", or "promote"
   action on a simulation record. It may show the command that reproduces a
   run, for an operator to run.

## 2. The data path

```
chronos scenario | explore | minimize  ──>  bundle (files + *-evidence.json)
chronos envelope BUNDLE OUT [bind=REPO] ──>  OUT/*-envelope.json   (envelope v1)
operator: intelos ingest envelope FILE  ──>  ledger record, source "chronos"
Studio: ledger (live)  +  bundle files read through the server bridge (bridge)
```

- **Verdicts come from the ledger.** `chronos envelope` writes IntelligenceOS
  evidence envelopes v1 (ADR-0050). The operator ingests them; the Studio reads
  them like any other source, through the control API or the CLI bridge. This
  needs no change to IntelligenceOS's ledger, posture, or gates.
- **Detail comes from the bundle.** Each envelope's `detail` names the bundle's
  manifest, its SHA-256, and the files a view reads (trace, invariant report,
  scenario file, tables), each with its digest. The Studio's server bridge would
  read them from a directory an operator configures (proposed variable:
  `CHRONOS_EVIDENCE_DIR`), read-only, only files whose names the envelope gives
  and whose digests match. No Chronos service exists or is proposed.
- **Freshness** is IntelligenceOS's: an envelope written with `bind=REPO` goes
  stale when the Chronos checkout moves to another commit or the manifest
  changes.

## 3. Proposed register entries

The Studio's `Engine` type would gain `chronos` (label "Chronos", version "Rust
port, see the bundle's build"). Proposed capabilities, none `live` beyond what
the ledger already serves:

| id | Label | Maturity | Route | Basis |
|---|---|---|---|---|
| `rh-evidence` | Simulation evidence | live | `/rehearsal` | Ledger records of source `chronos` (`intelos log --source chronos`), ingested from `chronos envelope` |
| `rh-run` | Scenario, invariants, and faults of one run | bridge | `/rehearsal/[seq]` | The bundle's scenario file and `chronos-invariants/1` report, read through the server bridge |
| `rh-timeline` | Time axis of a run | bridge | `/rehearsal/[seq]` | The bundle's `chronos-trace-json/1` lines |
| `rh-topology` | Topology of a run | bridge | `/rehearsal/[seq]` | The nodes and links in the trace and the resolved cluster |
| `rh-exploration` | Exploration cells | bridge | `/rehearsal/[seq]` | `detail.cells` of a `simulation_exploration` record, and the bundle's tables |
| `rh-minimization` | Minimized counterexample | bridge | `/rehearsal/[seq]` | `detail.from` and `detail.to` of a `simulation_minimization` record, and the steps table |
| `rh-replay` | Replay a counterexample | design-only | `/rehearsal/[seq]` | The Studio shows the command; stepping through a replay in the browser is not designed |
| `rh-editor` | Scenario editor and fault injection | design-only | `/rehearsal/new` | Writing scenario and space files; nothing runs them from the Studio |

Live mode with no `chronos` records shows: "No simulation evidence. Run `chronos
envelope BUNDLE OUT`, then `intelos ingest envelope FILE`." Bridge capabilities
without `CHRONOS_EVIDENCE_DIR` show the variable to set.

## 4. The views

Each view lists what it reads, what it shows, and its empty or unavailable
state. Field names are Chronos's, as written by the revision named above.

### 4.1 Rehearsal (`/rehearsal`)

- **Reads:** ledger records with `source = "chronos"`.
- **Shows:** one row per record: `status`, `kind` (run, exploration,
  minimization), `subject` (`simulation:MODEL/NAME`), `title`, and staleness.
  Filters by model and kind. A group header repeats rule 1's label.
- **Empty:** the command in §3.

### 4.2 Run (`kind = simulation_run`)

- **Scenario panel** (`detail.scenario`; the scenario file
  `chronos-scenario/1`): model, catalog scenario, seed, conditions, cluster,
  horizon, workload, faults, `model_source`. The file's SHA-256 is shown.
- **Invariants panel** (the report `chronos-invariants/1`: `checks[]` with
  `id`, `title`, `kind`, `status` ∈ `pass | fail | not_exercised`,
  `observations`, `violations[]` with `tick`, `node`, `rule`, `message`):
  invariants first, then hypotheses under their own heading (rule 4).
  `not_exercised` is drawn as "not exercised", never as a pass.
- **Status line:** `status` and `title` from the envelope; for `inconclusive`,
  the reason the title gives (nothing exercised, or an unclean build).
- **Provenance:** `detail.build` (revision, tree, sources, Rust) and
  `detail.bundle` (manifest and its digests), with "verify with
  `chronos verify-evidence MANIFEST`".

### 4.3 Time axis (in the run view)

- **Reads:** the trace, `chronos-trace-json/1`: a header line (`events`,
  `trace_sha256`, `trace_schema`), then one object per event with `seq`,
  `tick`, `event`, and per event kind:

  | `event` | Fields |
  |---|---|
  | `SENT`, `DELIVERED`, `DROPPED` | `message`, `from`, `to`, `kind`, `body`; `reason` when dropped |
  | `TIMER` | `node`, `timer` |
  | `NOTE` | `node`, `kind`, `note` |
  | `INPUT` | `node`, `kind`, `body`, `delivered` |
  | `CRASH`, `RECOVER` | `node` |

  Every event also has `line`, its `chronos-trace/4` text.
- **Shows:** one lane per node over ticks; messages as arrows from `SENT` to
  `DELIVERED` (or ending at `DROPPED`); `CRASH` to `RECOVER` as a shaded span;
  each violation's `tick` and `node` as a marker that opens its message. Events
  at one tick keep their `seq` order (Chronos orders ties by insertion).
- **Must not:** interpolate between ticks, or show wall time.

### 4.4 Topology (in the run view)

- **Reads:** the node names of the trace (`node`, `from`, `to`) and, for
  ComputeMesh, the resolved cluster in the manifest's identity (`workers`,
  `slots`, `sync`).
- **Shows:** nodes and the links that carried messages, with counts of sent,
  delivered, and dropped messages per link, and the nodes that crashed.
- **Must not:** imply placement on real machines or networks.

### 4.5 Faults (in the run view)

- **Reads:** `faults[]` of a ComputeMesh scenario (`at`, `kind`
  `crash | power-loss | recover | partition | heal`, `node`); `CRASH`, `RECOVER`,
  and `DROPPED` events of the trace. A Raft scenario's catalog faults are in its
  code, so only the trace shows them.
- **Shows:** the schedule as written, beside what the trace shows happened.

### 4.6 Exploration (`kind = simulation_exploration`)

- **Reads:** `detail.space` (file, digest, target, seeds), `detail.explored`
  (`runs`, `found`), `detail.cells[]` (the axis columns, `runs`, `found`,
  `found_share`, `first_found_seed`, `runs_to_first_found`, `failing_checks` as
  `id:count;…`), and `detail.kept[]` (scenario files of found runs).
- **Shows:** the cells as a table, and for one or two axes a grid shaded by
  `found_share`, labelled "share of seeded runs of the model where the target
  failed". A cell with no found run reads "none in N runs", never "safe".
- **Links:** each kept scenario to its own run record, when one was ingested.

### 4.7 Minimization (`kind = simulation_minimization`)

- **Reads:** `detail.from` and `detail.to` (files and digests), `target`,
  `seed`, `candidates`, `kept`, `budget_spent`; the bundle's steps table
  (`step`, `pass`, `change`, `result` `kept | rejected | invalid`,
  `violations`).
- **Shows:** the two scenario files side by side, with removed and changed
  fields marked, and the steps. States that the result is 1-minimal for fixed
  passes, not the smallest possible (`detail.limitations`).

### 4.8 Replay (design only)

- **Shows today:** `detail.replay`, the command an operator runs
  (`chronos replay FILE.run` for Raft runs with a run file, otherwise
  `chronos scenario FILE DIR`), and that a replay reproduces the trace's SHA-256.
- **Not designed:** stepping a replay in the browser. It would need Chronos in
  the browser or a service, and neither is proposed.

### 4.9 Scenario editor (design only)

A form that writes `chronos-scenario/1` and `chronos-space/1` files for an
operator to run. It runs nothing (rule 7).

## 5. Acceptance criteria for an implementation

An implementation in the Studio meets this specification when, at least:

1. With `chronos` records in a workspace, `/rehearsal` lists them, and every
   page and export shows rule 1's label.
2. A run whose report has a failed hypothesis and passed invariants is drawn as
   its envelope's status, with the hypothesis in its own list.
3. Editing one byte of a bundle's trace makes the time axis unavailable, with
   both digests shown.
4. No simulation record appears in `/infrastructure`'s live panels, and the
   Overview's posture groups them apart.
5. No axis or tooltip shows a unit other than ticks.
6. The register, `/capabilities`, and `BACKEND_INTEGRATION_MATRIX.md` list the
   capabilities of §3 with their maturity.
7. The Playwright smoke tests cover the empty state, one record of each kind,
   and a tampered file.

## 6. Out of scope and open questions

- **Out of scope:** running simulations from the Studio; any Chronos service;
  showing simulation as monitoring; calibrating ticks to seconds without cited
  measurements; contracts (CodeProof gates them, ADR-0048).
- **For the owner and the IntelligenceOS maintainers:**
  1. Whether `chronos` joins the well-known sources in `src/evidence.rs` (not
     needed for ingest).
  2. Where the shared contract directory lives (`context2.md` §12): this file
     and ADR-0050 would move there once one is approved.
  3. Whether the run and timeline views should read through a future
     IntelligenceOS artifact store instead of a configured directory.
  4. **Simulation records count in a workspace's posture today.**
     [EXP-0047](docs/06-experiments/EXP-0047-intelligenceos-envelopes.md)
     ingested a run that fails by design, and `intelos status` turned the whole
     workspace FAIL. Rule 3 needs either a way for posture to set a source
     aside or group it, or the practice that designed counterexamples are
     ingested as contracts (`expect=detected`) or into a workspace kept for
     simulations. Until then, operators should follow that practice.

  **Answered 2026-12-20 by the owner
  ([ADR-0051](docs/05-decisions/0051-shared-simulation-evidence-contract.md)):**
  1. Yes. `chronos` is added as a well-known source and to the Studio
     capability register. It keeps its research maturity: ledger access is
     marked live, the run, timeline, topology, exploration, and minimization
     views are marked bridge (blocked on their own milestone), and replay and
     editor are marked design-only.
  2. In `intelligenceos/contracts/`. The envelope's canonical schema,
     semantics, and fixtures are `contracts/chronos/simulation-evidence/1/`,
     pinned by digest. This file describes the fields in prose and keeps no
     schema copy. The other formats move only when something consumes them.
  3. Deferred: the views and an artifact store are their own reviewed
     milestone.
  4. Proposed in a draft IntelligenceOS pull request, not merged. Records that
     satisfy the contract get their own `simulation` group and verdict. The
     workspace verdict covers operational evidence only, and an empty
     operational group is inconclusive. `gate -r chronos` still requires
     simulations explicitly. A record that claims the contract and breaks it
     stays operational and never passes. Until it is merged, the practice
     above still applies.

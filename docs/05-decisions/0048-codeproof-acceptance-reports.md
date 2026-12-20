---
title: "ADR-0048 — CodeProof acceptance reports and regression contracts (I4)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0048 — CodeProof acceptance reports and regression contracts (I4)

## Context

[ADR-0045](0045-intelligenceos-reliability-engine.md) set milestone I4: Chronos's
evidence in CodeProof's own format, and regression contracts from saved
counterexamples. It decided that CodeProof gets its own format, and that no
competing schema is invented.

The format was read from CodeProof 0.34.0 at `6682300`, read-only, in
`src/accept/evidence.rs` and `src/accept/policy.rs`:

- **An acceptance report, schema `1.0.0`**, has these fields:
  - `schema_version`, `tool_version`, and `generated_at` (RFC 3339);
  - `subject`: `{kind, name, version?, digest?}`, where `kind` is one of
    `software`, `model`, `agent`, `dataset`, or `infrastructure`;
  - `verdict`;
  - `checks`;
  - optional `sources` (`{kind, path, digest}`), `limitations`, and `seal`.
- **A check has these fields:**
  - `id` (dotted) and `title`;
  - `kind`: `static`, `observed`, `statistical`, `judgment`, or `formal`;
  - `verdict`: `pass`, `fail`, `inconclusive`, or `info`;
  - `measurements` (string to number) and `attributes` (string to string);
  - an optional `estimate`;
  - `evidence` and `reasons` (lists of strings).
- **CodeProof recomputes the verdict** from the checks:
  - fail if any check fails;
  - inconclusive if any check is inconclusive or none passes;
  - pass otherwise.
- **A report without a `seal` loads as `unverified`.** Its checks are not
  demoted. A policy with `require_signed_evidence` blocks it.
- **A release policy** is TOML: `[policy]` and `[[rules]]`.
  - A rule selects checks by an id glob and may restrict their `kinds`.
  - Without a `metric`, a rule requires every matched check to pass.
  - With a `metric` and `min`/`max`, it compares a measurement.
  - An `info` check does not pass a rule that requires a pass.
  - Missing evidence is `unresolved`, never satisfied.
  - A check's own verdict always counts, even under a `metric`. A `fail`
    check violates every rule that matches it, whatever its measurements
    (`policy.rs`: "a failed check cannot be rescued").

Chronos already writes evidence bundles:

- **`scenario FILE DIR`** ([ADR-0046](0046-scenario-interface-and-reports.md),
  [ADR-0047](0047-computemesh-model.md)) writes a `chronos-invariants/1` report and
  a `chronos-evidence/1` manifest.
- **The manifest** records the scenario file's text and SHA-256, the resolved
  values, and the trace's digest.
- **Its build provenance** records the source revision, whether the tree was
  dirty, and the SHA-256 of the sources.

The constraints carried from ADR-0045 and the brief are:

- Chronos never writes a `seal` or a signature.
- It never claims `formal` evidence or a proof.
- Independent review gates stay with their holders.

## Decision

### 1. `accept MANIFEST|DIR OUT [at=TIME]`

This is a new command, in Rust only, like `scenario`. It takes one
`chronos-evidence/1` manifest written by `scenario`, or a directory of them, and
writes one CodeProof acceptance report per run, `OUT/NAME-acceptance.json`.

**Before anything is written:**

- Each manifest is verified as `verify-evidence` would. A bundle with any
  problem is refused (exit 2).
- So is a manifest of any other command.
- The report is built from the verified files alone. Nothing is run again.

**The report:**

- `schema_version` is `1.0.0`.
- `tool_version` is `chronos-rust <version> (<revision>)`, from the bundle's
  build provenance.
- `generated_at` is the time of writing in UTC, to the second, or the RFC 3339
  `at=` given. Everything else in the report depends only on the bundle, so with
  `at=` the same bundle gives the same bytes. The time is metadata, not a
  decision of the simulation.
- `subject`:
  - `kind` is `software`: Chronos's own code that ran the scenario;
  - `name` is `chronos/raft` for the educational Raft, or
    `chronos/computemesh-1.2.1-model` for the model;
  - `version` is the source revision;
  - `digest` is `sha256:<sources>`.

  The subject is never ComputeMesh. A ComputeMesh run's subject is Chronos's
  model of it.
- `verdict` is computed by CodeProof's rule, so that CodeProof's recomputation
  agrees with it.
- **`sources`:**
  - the manifest;
  - the invariant report;
  - the trace as JSON lines;
  - the run file, when there is one.

  Each has `kind` `chronos-evidence`, `chronos-invariants`, `chronos-trace-json`,
  or `chronos-run`, the path relative to the report, and `sha256:<hex>`.
- **`limitations`:**
  - the invariant report's own;
  - that the report is unsealed and is graded `unverified` until a holder of an
    evidence key seals it;
  - that the results are simulated and not measured on hardware;
  - for a dirty tree, that the build did not come from a clean revision.
- **No `seal`.**

**One check per check of the invariant report.** Every check has:

- `id`: `chronos.<name>.<check-id>`, where `<name>` is the scenario file's
  `name`, for example `chronos.computemesh-power-normal.i9-durable-outcomes-survive`;
- `title`: the check's own title;
- `kind`: `observed`. These specific executions behaved this way.
- `verdict`:

  | Chronos | CodeProof |
  |---|---|
  | invariant `pass` | `pass` |
  | invariant `fail` | `fail` |
  | invariant `not_exercised` | `info`, with the reason "not exercised in this run: nothing to examine" |
  | hypothesis (ADR-0047), any status | `info` |

  A hypothesis is a claim about the modeled code, not a property Chronos
  promises. A policy that wants it can bound its `violations`.
- `measurements`: `violations` and `observations`.
- `attributes`:
  - `tool` (`chronos`), `tool_version`, and `source_revision`;
  - `evidence_class` (`simulated result`);
  - `chronos_kind` (`invariant` or `hypothesis`) and `chronos_status`;
  - `model`, plus `model_source` for ComputeMesh;
  - `scenario` (the scenario label), `seed`, and `scenario_sha256`;
  - `trace_sha256` and `trace_lines`;
  - `replay_command`: `chronos scenario <file> <dir>`.

  The scenario file holds the run's whole schedule: workload, faults, and
  conditions. Its SHA-256 therefore stands in for the integration document's
  `schedule_sha256`.
- `evidence`: the invariant report's and the trace's file names.
- `reasons`: each violation as `counterexample: <message>`, CodeProof's own
  convention, the first 20 and then `… and N more`.

A ComputeMesh report adds one more check, `chronos.<name>.measurements`. It has
kind `observed`, verdict `info`, and the run's measurements as `measurements`:
reruns, overlap ticks, and so on.

### 2. Regression contracts

A **regression contract** is a saved counterexample and a CodeProof rule over its
check ids. Three commands produce and check it.

**`contract MANIFEST DIR expect=fixed|detected [checks=ID,...]`** saves a
contract from a verified `scenario` bundle into a new directory `DIR`:

- **`scenario.json`**: the scenario file, byte for byte, from the manifest.
- **`contract.json`** (`chronos-contract/1`) records:
  - the name, the `expect` mode, the model, and the seed;
  - the scenario file's SHA-256;
  - what was captured: the trace's SHA-256, the source revision, the tree state,
    and the sources' SHA-256;
  - for each contracted check: its CodeProof id, its Chronos id and kind, its
    violations, and its first counterexample message.
- **`codeproof.policy.toml`** holds one rule per contracted check, with
  `kinds = ["observed"]`, `on_inconclusive = "block"`, and
  `subjects = ["software"]`. Each rule has no metric: it requires the
  contract's own check, `chronos.contract.<name>.<check-id>.<mode>`, to pass.
  The mode, `fixed` or `detected`, is part of the id, so the policy, pinned by
  its digest, binds the expectation as well as the checks.

The two modes say what passing means:

- `expect=fixed`: the counterexample must no longer reproduce once the defect
  is fixed. An invariant must pass; a hypothesis must have no violations.
- `expect=detected`: the checker must go on finding the counterexample, at
  least one violation. This guards against a checker that is weakened, or a
  model change that hides the failure.

`checks=` names Chronos check ids. By default the contract covers every check
with violations. A bundle with none is refused, and so is `expect=detected` on a
check with none.

A scenario that names a lab script is refused: the manifest records the script's
digest but not its text.

**`contract-check DIR OUT [at=TIME]`** checks a contract:

1. It refuses (exit 2):
   - a `contract.json` of another schema;
   - a `scenario.json` or a `codeproof.policy.toml` whose SHA-256 differs from
     the contract's;
   - a `contract.json` that does not judge exactly the checks the policy's
     rules name, in the policy's mode. An edited `expect` is caught here.
2. It runs the scenario, as `scenario` does, into `OUT`.
3. It writes the run's acceptance report, `OUT/NAME-acceptance.json`, as
   `accept` would.
4. It judges each contracted check against that report and writes
   **`OUT/NAME-contract-acceptance.json`**, a second acceptance report `1.0.0`:
   - the same subject, `tool_version`, and limitations as the run's report, with
     one limitation first: a pass for `expect=detected` means the checker still
     finds the counterexample, not that the modeled system is correct;
   - `sources`: `contract.json` (`chronos-contract`), the run's report
     (`chronos-acceptance`), and the run's own sources;
   - one check per contracted check: `chronos.contract.<name>.<check-id>.<mode>`,
     kind `observed`, verdict `pass` when the expectation held and `fail` when
     it did not, the run's measurements plus `met` (1 or 0), the run's
     attributes plus `contract_expect`, `contract_expectation`,
     `contract_observed`, `contract_sha256`, `contract_policy_sha256`,
     `captured_trace_sha256`, and `trace_as_captured` (`yes` or `no`); its
     reasons start with "expected …, observed …" and then the run's
     counterexamples.
5. It prints, for each contracted check, the expectation and what was observed,
   and whether the trace's SHA-256 still equals the captured one. That is
   information only: a change to the code may change the trace without breaking
   the contract.

It exits 0 when every contracted check meets its expectation, 1 when one does
not, and 2 for a refused input. CodeProof's gate, given the policy and the
contract report, must reach the same answer. EXP-0045 checks that.

**Where the rule belongs.** The policy is written for CodeProof's pipeline. It
belongs there, pinned by its digest (`--policy-digest`), and not with the change
it judges. Chronos writes no approval, no decision record, and no transparency-log
entry.

## Alternatives considered

- **Judge `expect=detected` in the policy itself**, with `metric = "violations"`
  and `min = 1` over the run's own report. This was the first design. CodeProof
  never lets a failed check satisfy a rule, so the gate blocked a contract whose
  counterexample still reproduced (EXP-0045 records it). Rejected: Chronos
  judges the expectation, writes the judgement as an observed check, and the
  policy only requires that check to pass. CodeProof's semantics stay as they
  are.

- **Write the acceptance report from `scenario` directly.** This would change
  the bytes and artifact list of I2's and I3's bundles. It would also convert
  without first verifying. Rejected: `accept` reads only verified bundles.
- **`not_exercised` as `inconclusive`.** Most Raft runs leave some families
  unexercised, so almost every report would be inconclusive and every gate would
  escalate. `info` says what is true: there was no evidence either way. A rule
  that needs that check stays unresolved, which is what CodeProof wants for
  missing evidence. Rejected.
- **Hypotheses as `fail`.** A failing hypothesis is a question about the modeled
  code, not a Chronos defect. It would fail every report of a run that found one.
  Rejected; `info` with `violations` lets a policy choose.
- **A deterministic `generated_at`**, such as the commit time or the epoch. It
  would misstate when the report was written. Rejected; `at=` gives
  reproducibility when it is wanted.
- **New typed fields** for seeds and schedules. That is a CodeProof schema
  change, to be proposed there (ADR-0045). Rejected here.
- **Seal reports with a Chronos key.** A key held by the agent that wrote the
  evidence would vouch for nothing, and it would bypass the review gate.
  Rejected.

## Consequences

- CodeProof can gate on Chronos runs with rules over `chronos.*` ids. Until
  someone with an evidence key seals the reports, they are `unverified`, and a
  policy that requires signed evidence blocks them. That is intended.
- A policy over a run's own report that requires every matched check to pass
  escalates on an unexercised invariant or a hypothesis (`info`). A rule with
  `metric = "violations"` and `max = 0` asks instead for no violations, and
  accepts `info` checks with none. EXP-0045 shows both.
- The pinned policy binds the checks and the mode, not the scenario: the gate
  cannot see which scenario ran. `contract.json` records the scenario's SHA-256
  and the contract report carries it as `scenario_sha256`, but a contract
  directory edited as a whole (scenario, record, and digests together) would
  still match a policy that names the same check ids. The contract directory
  belongs in CodeProof's pipeline beside the policy, not in the change it
  judges. EXP-0045 records this.
- A contract is only as stable as its check ids. Renaming a check or a scenario
  breaks the contract, visibly: the rule becomes unresolved.
- Plans (`experiment`, `report`) are not converted. Their runs reach CodeProof
  once I5 turns its explorations into scenario bundles.

## Evidence

[EXP-0045](../06-experiments/EXP-0045-codeproof-acceptance.md) records the tests.
It also records CodeProof 0.34.0, built at `6682300` from its locked dependencies,
reading Chronos's reports and gating on the contracts' policies.

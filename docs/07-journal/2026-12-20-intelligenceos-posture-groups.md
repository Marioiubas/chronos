---
title: "2026-12-20 — Owner's answers: a shared simulation-evidence contract and posture groups"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — Owner's answers: a shared simulation-evidence contract and posture groups

## Intent

The owner answered the open questions of I6 and approved a narrowly scoped
posture correction in IntelligenceOS. It is to be prepared on a separate
branch as a draft pull request for review, not merged or deployed. The
decision on the Chronos side is
[ADR-0051](../05-decisions/0051-shared-simulation-evidence-contract.md).

## Changes and rationale

- **In IntelligenceOS** (branch `claude/posture-evidence-groups`, draft pull
  request Marioiubas/intelligenceos#12, base `a348084`):
  - **`contracts/`** holds the first shared contract,
    `chronos.simulation-evidence/1`. It contains a schema, semantics, 9 real
    valid fixtures written by Chronos at `7a81738`, and 12 invalid fixtures,
    with digests pinned in `MANIFEST.json`.
  - **Posture groups.** A record is a simulation only if it satisfies every
    rule of the contract, so a producer's label alone cannot move a failure
    out of operational posture. The workspace verdict covers operational
    evidence only, and an empty operational group is inconclusive.
    Simulations have their own verdict. Explicit gates (`-r chronos`) are
    unchanged.
  - **`status --source`** is a display filter only.
  - **`chronos` registration.** `chronos` is a known source, and the Studio
    register has Chronos entries labelled live, bridge, or design-only.
- **In Chronos**: documentation only.
  - ADR-0051;
  - the answers in `RELIABILITY_STUDIO_SPEC.md` §6 and
    `CHRONOS_STARTUP_INTEGRATION.md` §9;
  - a follow-up note in EXP-0047;
  - status, handoff, and backlog.

  No code, fixture, dataset, or licence changed.
- **Why a contract instead of an exclusion setting.** The owner rejected an
  unrestricted exclusion. Classifying by the contract's own status rules means
  a record that says "simulation" but breaks them stays operational and
  cannot count as a pass.

## Verification

All of the following ran locally on Linux with Rust 1.97.0 and Node 22. None
of it ran on hosted CI.

- **IntelligenceOS baseline at `a348084`:** 89 tests pass.
- **IntelligenceOS at the pull request's head:**
  - `cargo test --locked`: 106 pass (74 unit, 18 CLI, 14 platform);
  - `cargo clippy --all-targets -D warnings`: clean;
  - `cargo fmt`: no changes.
- **Studio:**
  - `tsc` and `eslint`: pass;
  - the generated capability matrix: up to date;
  - Playwright: 49 pass, including 2 new tests. One deploy and rollback test
    fails on a strict-mode locator, and it fails identically at `a348084`.
- **Schema:** in the scratchpad, Python `jsonschema` (Draft 2020-12) validated
  all valid fixtures and rejected all invalid ones. Python is not committed.
- **Chronos:** `java tools/Chronos.java verify`. No Rust changed, so
  `cargo test` was not re-run for this entry.

## Limitations

- The pull request is a proposal: it is not reviewed, merged, or accepted.
  Until it is merged, EXP-0047's behaviour is IntelligenceOS's.
- Source names are self-asserted, and bundles are unsealed. The contract checks
  consistency, not authenticity.
- Only the envelope is a shared contract so far.
- No acceptance contract or release pin was written or changed, since those
  belong to Noetform Assurance.

## AI assistance

The AI assistant wrote the IntelligenceOS change, the contract, the tests, and
these notes, under the owner's written approval. No review or sign-off was
written by the agent.

## Follow-up: review corrections (same day)

An independent read-only review of the pull request at `1574474` approved the
design. Two findings had to be fixed before merge; both are fixed at
`b910b30`, and the pull request stays a draft.

- **PG-01, schema and consumer parity.**
  - The schema now states every rule.
  - The consumer checks the schema keyword by keyword, plus five documented
    consistency rules.
  - `tests/contract_differential.rs` compares the consumer with the
    `jsonschema` crate on 9,788 mutants of the nine fixtures: 0 disagreements.
  - Python `jsonschema` agrees with the crate on every mutant. That
    cross-check ran in the scratchpad only.
  - Removing any one of four consumer checks made the test fail.
- **PG-02, counted status.** Every entry carries `counted_status` beside
  `status` and `effective`. Counts, gates, routing gates, and the Studio use
  it.
- **Pre-existing Studio test.** The Studio test failure is recorded as
  Marioiubas/intelligenceos#13. It depends on timing and is not caused by the
  pull request.

**Verification.** Locally, 112 Rust tests pass, and the full Studio suite
passed 51 of 51 in three runs. The pull request's self-hosted CI job also ran
the 112 Rust tests and passed.

**Chronos.** Code and fixtures are unchanged. Only the schema digest quoted in
ADR-0051, the decisions index, and the handoff changed.

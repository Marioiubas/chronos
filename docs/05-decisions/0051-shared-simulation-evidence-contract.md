---
title: "ADR-0051 — Chronos's simulation evidence as a shared contract, and posture groups in IntelligenceOS"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0051 — Chronos's simulation evidence as a shared contract, and posture groups in IntelligenceOS

## Context

[EXP-0047](../06-experiments/EXP-0047-intelligenceos-envelopes.md) found that
IntelligenceOS counted Chronos's simulation records in a workspace's single
posture verdict. One run that fails by design (`power-later-torn`) turned the
whole workspace FAIL, although nothing about a real system had failed. A ledger
holding only passing simulations would have passed. The Reliability Studio
specification (`RELIABILITY_STUDIO_SPEC.md` §6) and
`CHRONOS_STARTUP_INTEGRATION.md` §9 listed this and other questions for the
owner.

On 2026-12-20 the owner answered them:

- **Posture.** Approved a narrowly scoped correction in IntelligenceOS, on a
  separate branch, as a draft pull request for review, neither merged nor
  deployed. The owner set these requirements:
  - **Separation.** Explicit grouping must separate operational verification
    from research and simulation evidence. An unrestricted exclusion setting is
    not acceptable.
  - **Classification.** Simulation evidence is recognised through validated
    contract semantics, never through a label the producer controls.
  - **Visibility.** Simulation failures stay visible as failures within their
    own group, and successful simulations never establish operational
    correctness.
  - **Missing evidence.** An empty operational group is inconclusive.
  - **Gates.** Explicit source and subject gates (`gate -r chronos`) are
    preserved, and release acceptance stays independently controlled.
  - **`--source` filter.** Approved for presentation only.
- **Shared contracts.** Approved `intelligenceos/contracts/` as the shared
  integration-contract directory:
  - It holds versioned schemas, golden and invalid fixtures, semantics,
    ownership and compatibility rules.
  - Chronos remains producer and semantic owner of its simulation formats.
  - There are no independently editable duplicate canonical schemas; pinned
    digests are used instead.
  - Acceptance contracts and authoritative release pins stay with Noetform
    Assurance.
- **Registration.** Approved Chronos as a well-known IntelligenceOS source and
  in the Studio capability register. Its research maturity is kept, and each
  capability is labelled accurately. Full Reliability Studio views and an
  artifact store are deferred to their own reviewed milestone.
- **CI.** The owner will address the GitHub Actions billing block. No claim of
  independent CI acceptance until both Java and Rust jobs actually run and pass.
- **Licensing.** Chronos stays private and proprietary. The rights-reserved
  notice in `LICENSE` is kept, and no open-source licence is applied without
  further approval.
- **Dependencies.** The Rust standard-library-only rule of
  [ADR-0041](0041-rust-port.md) stays. An exception needs an ADR with measured
  benefits, a dependency review and the reproducibility implications.

## Decision

1. **The canonical contract lives in IntelligenceOS.** The canonical definition
   of the envelope that `chronos envelope` writes (ADR-0050) is
   `contracts/chronos/simulation-evidence/1/` in IntelligenceOS:
   - the schema `envelope.schema.json`, SHA-256
     `b1d3ac228ae4dd3769c44abeb454b43ff861d13cde1bc68221472f5cbeb05c27`;
   - the semantics in its `README.md`;
   - 9 valid fixtures written by this repository's `envelope` command at
     `7a81738` (explorations from the bundles committed at `5ed71c4`);
   - 12 invalid fixtures;
   - pins in `contracts/MANIFEST.json`.

   Chronos keeps **no copy** of the schema. ADR-0050 and
   `RELIABILITY_STUDIO_SPEC.md` describe the fields in prose and refer to the
   contract by path and digest.
2. **Chronos owns the meaning.** A change to what a field means, or to which
   status a record may carry, starts as an ADR here. It then lands in
   IntelligenceOS as one reviewed change that updates the schema, fixtures,
   manifest pins and consumer together. A change of meaning is a new version
   (`/2`); IntelligenceOS refuses versions it does not know.
3. **The status rules are part of the contract.** They are the rules this
   repository already applies (ADR-0050):
   - `fail` exactly when an invariant failed;
   - `pass` only with no failed and at least one exercised invariant, from a
     clean build at a 40-hex revision;
   - explorations and minimizations are `info`.

   IntelligenceOS refuses any other combination, so the contract is checked
   against Chronos's own semantics, not against a label.
4. **No change to Chronos's code or output.** The envelopes Chronos writes
   already satisfy the contract: all nine fixtures are its unmodified output.
   Chronos still never ingests, seals, signs or calls IntelligenceOS.
5. **The posture correction is IntelligenceOS's.** It is proposed in the draft
   pull request
   [Marioiubas/intelligenceos#12](https://github.com/Marioiubas/intelligenceos/pull/12)
   and is **not merged**.
   - Records that satisfy the contract count in a `simulation` group with its
     own verdict.
   - The workspace verdict and a gate without requirements cover operational
     evidence only.
   - `gate -r chronos…` is unchanged.
   - A record that claims the contract and breaks it stays operational and
     can never count as a pass.
6. **Only the envelope moves now.** Chronos's other formats (scenario,
   trace, invariant report, bundle manifest, space and minimize tables) stay
   in this repository. They move into `contracts/` only when something in
   IntelligenceOS consumes them, which is the Reliability Studio views'
   milestone.

### Revised after review (2026-12-20)

An independent read-only review of the pull request at `1574474` approved the
design and found two gaps. Both are corrected at `b910b30`, and the pull
request is still a draft.

- **PG-01, parity.** The consumer did not enforce everything the schema
  required. The schema now states the whole contract, including:
  - the title prefix for each status;
  - `bundle.verify`, `replay`, `scenario.seed` and `trace.events`;
  - `invariants.verdict` and its agreement with `failed`;
  - the shape of each `failing` entry;
  - run status in both directions.

  The consumer checks the schema keyword by keyword. It also checks five
  cross-field consistency rules:
  - `detail.model` is the subject's model;
  - the manifest and `verify` names match the subject;
  - the title names the record;
  - a run's scenario name is the subject's, and its title states the seed;
  - the `failing` list agrees with the counts.

  The schema digest is now
  `b1d3ac228ae4dd3769c44abeb454b43ff861d13cde1bc68221472f5cbeb05c27`. Chronos's
  output did not change: all nine fixtures satisfy the revised contract as
  written. A differential test compares the consumer with an independent JSON
  Schema validator on 9,788 mutants, with 0 disagreements.
- **PG-02, counted status.** Group counts had followed the effective status.
  They now follow a new `counted_status`, under which a contract error never
  counts as a pass.

## Alternatives

- **An `exclude_sources` setting** (this repository's first suggestion).
  Rejected by the owner: an operator or producer could set any failing source
  aside.
- **Keep the schema in Chronos and copy it into IntelligenceOS.** Two editable
  copies would drift. Pinning one copy by digest gives the owner the meaning
  without a second file.
- **Ingest designed counterexamples into a separate workspace.** This remains
  a workable practice, but it leaves the default posture wrong for anyone who
  does not follow it.

## Consequences

- Until the pull request is reviewed and merged, IntelligenceOS's released
  behaviour is EXP-0047's: simulation records count in the single verdict.
  Operators should keep designed counterexamples out of operational
  workspaces until then.
- Once it is merged, a failing simulation no longer fails a workspace, and
  passing simulations alone no longer pass one. A release that should depend
  on simulations must require them explicitly (`-r chronos` or a subject).
  Which requirements a release must meet is not decided here.
- The contract checks structure and consistency, not authenticity. Envelope
  sources are self-asserted, and bundles are unsealed (ADR-0050).
- A future change to Chronos's envelope must be made in both repositories, in
  order: this ADR's successor first, then the contract change. The pinned
  digests make a silent drift fail IntelligenceOS's tests.

## Validation

All of the following ran locally, not on CI:

- IntelligenceOS's tests at the pull request's head pass:
  - 106 Rust tests;
  - `cargo fmt`;
  - `cargo clippy -D warnings`;
  - the Studio typecheck and lint;
  - 49 Playwright tests.
- One Playwright test fails, and it fails identically at the base commit
  `a348084`.
- The Rust tests include:
  - the EXP-0047 ledger through the library and through the real `intelos`
    binary;
  - the manifest digests and the schema pin;
  - every valid and invalid fixture.
- In a scratch environment, every valid fixture validates against the schema
  and every invalid fixture is rejected (Python `jsonschema`, Draft 2020-12;
  not committed).
- See the [journal entry](../07-journal/2026-12-20-intelligenceos-posture-groups.md).
  None of this is a review or an acceptance.

## Relationships

- Follows [ADR-0050](0050-reliability-studio-and-envelopes.md) and answers its
  open questions.
- Keeps [ADR-0041](0041-rust-port.md)'s dependency rule.
- Part of the IntelligenceOS line of
  [ADR-0045](0045-intelligenceos-reliability-engine.md).

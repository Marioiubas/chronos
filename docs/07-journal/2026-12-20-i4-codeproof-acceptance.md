---
title: "2026-12-20 — I4: CodeProof acceptance reports and regression contracts"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — I4: CodeProof acceptance reports and regression contracts

## Intent

The owner asked: "Start I4". I4 is the fourth IntelligenceOS milestone of
[ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md):

- Chronos's evidence in CodeProof's own acceptance format;
- regression contracts from saved counterexamples.

The format was read from CodeProof 0.34.0's source at `6682300`, read-only. The
decision is [ADR-0048](../05-decisions/0048-codeproof-acceptance-reports.md),
written before the code. The evidence is
[EXP-0045](../06-experiments/EXP-0045-codeproof-acceptance.md).

## Changes and rationale

- **`rust/src/acceptance/`** (new module, pure, std only) has these parts:
  - `acceptance(bundle, generated_at)`: maps a verified `scenario` bundle
    to an acceptance report `1.0.0`:
    - subject `software` `chronos/raft` or `chronos/computemesh-1.2.1-model`;
    - every check `observed`;
    - invariants `pass`/`fail`;
    - unexercised invariants, hypotheses, and ComputeMesh's measurements
      `info`;
    - counterexamples as `reasons`;
    - sources with their SHA-256;
    - limitations that say simulated and unsealed;
    - no seal.
  - `contract(bundle, expect, checks)`: the `chronos-contract/1` record and
    the CodeProof policy, one rule per contracted check.
  - `judge` and `contract_report`: each expectation against a fresh run, as
    a second acceptance report whose checks pass when the expectation held.
  - `check_contract_files`: the schema, both SHA-256s, and that the record
    judges exactly the checks the policy names in its mode.
  - Strict RFC 3339 times, and TOML string escaping.
- **`rust/src/app/accept_run.rs`**: the commands' file work.
  - `now()` is the only wall-clock read in Chronos. It sets `generated_at`,
    which is metadata, never a simulation decision; `at=` replaces it.
- **`main.rs`**:
  - `accept MANIFEST|DIR OUT [at=TIME]`;
  - `contract MANIFEST DIR expect=fixed|detected [checks=ID,...]`;
  - `contract-check DIR OUT [at=TIME]`, which exits 0, 1, or 2 for refused
    files.

  These are Rust-only commands, so Java's usage text, a parity fixture, is
  unchanged.
- **Tests:**
  - 10 unit tests in `src/acceptance/tests.rs`;
  - 5 command tests in `src/app/accept_run_tests.rs`, on real Raft and
    ComputeMesh bundles.
- **Docs:**
  - ADR-0048 and EXP-0045, with their index rows;
  - status, handoff, and backlog;
  - the integration document's section 4 and milestone table;
  - the `rust/README.md` I4 section.

## Corrections made during the work

- **The first design of `expect=detected` was wrong.** It was a policy rule
  over the run's own report: `metric = "violations"`, `min = 1`. CodeProof's
  gate blocked it while the counterexample still reproduced, because CodeProof
  never lets a failed check satisfy a rule. The contract now has its own
  report: Chronos judges the expectation, and the policy requires that
  judgement to pass. CodeProof's semantics were left as they are. ADR-0048
  records the rejected design.
- **An edited `expect` was judged silently.** Changing `detected` to `fixed` in
  `contract.json`, or the reverse, changed the judgement without touching the
  pinned policy. The mode is now part of the contract check's id
  (`….fixed` or `….detected`), and `contract-check` refuses a record that does
  not match its policy. That change is its own commit, `bbe0fa6`.

## Verification

- **`cargo fmt`; `cargo clippy --release --all-targets`:** no warnings.
- **`cargo test --release`:** 595 unit tests (1 ignored, EXP-0044's sweep) and
  82 parity tests pass.
- **EXP-0045, at `bbe0fa6` with a clean tree:**
  - CodeProof 0.34.0, built locally from its locked dependencies, loaded four
    reports as `unverified`;
  - its gate agreed with `contract-check` on six contracts;
  - changed contract files were refused with exit 2.
- **`java rust/tests/jdk/ParitySweep.java rust/target/release/chronos`:**
  `checks=87 failures=0`.
- **`java tools/Chronos.java verify`:** passes. It ran 788 tests, the
  architecture rules, and 221 Markdown files with 2,370 local links, and checked
  the packaged demos against their fixtures (Temurin JDK 25, Linux).

## Limitations

- **The reports are unsealed.** An unsealed report edited by hand passes the
  gate, graded only `unverified`. A seal belongs to a holder of an evidence
  key, not to Chronos.
- **The pinned policy binds the checks and the mode, not the scenario.** The
  contract directory belongs beside the policy in CodeProof's pipeline.
- **Not converted:** plans, and Raft scenarios that name a lab script.
- **Not reviewed.** The code was written by an AI assistant (Claude) and has
  not been independently reviewed. CodeProof was only run locally, on files.
- **Hosted CI is still blocked** by the account's billing.

## Next

I5: bounded fault exploration, minimization, and a seeded fault benchmark
suite, with its own ADR first.

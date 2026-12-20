---
title: "2026-12-20 — A proposal for a Sandbox lifecycle model (ADR-0055)"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — A proposal for a Sandbox lifecycle model (ADR-0055)

## Intent

Sandbox's roadmap Phase 8 asks Chronos to model Sandbox's execution lifecycle and find races between
revocation, approval, expiry, cancellation, restarts and stale leases, as candidates for Sandbox's own
regression tests. ADR-0045 §6 keeps security scenarios as questions, so the model is proposed first.

## Changes and rationale

- [ADR-0055](../05-decisions/0055-sandbox-lifecycle-model.md), proposed, on
  `proposed/sandbox-lifecycle-model`.
- `rust/src/sandbox/`:
  - a state machine read from Sandbox `ee6ab8b`;
  - nine properties (six invariants, three hypotheses);
  - small-scope exhaustive search;
  - four proposed fixes as flags.
- `rust/sandbox/`: committed exploration, counterexample and prediction fixtures, checked by a test.
- A real spot-check first (macOS, SIGKILL of `brokerd`): the workload outlived the daemon while the
  CLI reported the session stopped. This is what L3 predicts for `macos-pin`.

## Verification

- `cargo test --release`: 653 + 82 pass, 12 of them new.
- `cargo clippy --release --all-targets -D warnings` and `cargo fmt --check` are clean.
- No JDK is installed locally. The Java build is unchanged, and CI runs `java tools/Chronos.java
  verify`.

## Open

- The owner's three questions in ADR-0055.
- The Sandbox side (ADR-063 there): regression tests, fixes, and the comparison with real fault
  injection.

AI assistance: Claude Code (Opus 5.5).

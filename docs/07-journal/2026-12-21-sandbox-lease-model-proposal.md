---
title: "2026-12-21 — A proposal for a two-host lease model (ADR-0058)"
type: journal
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# 2026-12-21 — A proposal for a two-host lease model (ADR-0058)

## Intent

Sandbox built attempt fencing (its ADR-068) and expiring leases across hosts (its ADR-071) on its branch
`phase15-leases`. ADR-071 states that ADR-0055's model has no fences or leases and that a two-host
extension would be proposed here, as modeled behavior only. This session builds that extension as a
separate model and proposes it.

## Changes and rationale

- [ADR-0058](../05-decisions/0058-sandbox-lease-model.md), proposed, on `proposed/sandbox-lease-model`,
  stacked on `proposed/sandbox-lifecycle-model`. 0056 and 0057 are used on another open proposal branch,
  so 0058 is the next number free everywhere.
- `rust/src/sandbox/leases/`: a scheduler, two brokers, partitions, host clocks skewed from the
  scheduler's, lease grant/renew/lapse, per-host fences, teardown, reassignment, and an effect receiver
  with or without fence checks; three invariants and four witnesses; exhaustive breadth-first search.
- `rust/sandbox/leases/`: the exploration summary and seven counterexamples, checked by a test.
- ADR-0055's model and fixtures are unchanged (one line in `sandbox/mod.rs` declares the new module).

## Results (modeled behavior)

- Under ADR-071's rule, X1 (one attempt across hosts) holds; the witnesses show reassignment, renewal and
  lapse under partition all happen.
- X1 fails when the scheduler reassigns at plain expiry (12 steps), when real skew exceeds the assumed
  bound (15), and when hosts do not end lapsed attempts (14: the partition hazard).
- E1 fails under the rule itself (16 steps): an effect sent before the lapse lands after reassignment.
  A fence-checked receiver refuses it in every configuration.

## Verification

- `cargo test --release`: 665 + 82 pass (1 ignored, EXP-0044's sweep), 12 of them new.
- `cargo clippy --release --all-targets -- -D warnings` and `cargo fmt --check` are clean (local stable
  toolchain; CI pins 1.97.0).
- Hosted CI does not run: the account's Actions jobs are refused for a billing or spending-limit reason
  (the open owner item in the backlog), as on ADR-0055's pull request.

## Open

- The owner's three questions in ADR-0058, after ADR-0055's.
- Reproducing the counterexamples is Sandbox's and ComputeMesh's.

AI assistance: Claude Code (Opus 5.5).

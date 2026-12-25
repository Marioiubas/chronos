---
title: "2026-12-25 — The first part for main"
type: journal
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# 2026-12-25 — The first part for main

## Done

- [ADR-0072](../05-decisions/0072-landing-the-work-branch.md): this branch is 645 commits ahead of `main` at `31d1eea`, so it lands in parts. Part 1, the evidence checker and the `envelope` command, is the draft
  [pull request 6](https://github.com/Marioiubas/chronos/pull/6). It cannot make a bundle, only check one.
- Ten envelopes from a clean build at `31d1eea`. All satisfy IntelligenceOS's schema, and its program places them in the simulation group.
- `rust/tests/contract_envelopes.rs`: two bundles, committed, give the envelopes that IntelligenceOS pins.
- In [IntelligenceOS pull request 17](https://github.com/Marioiubas/intelligenceos/pull/17): what the first reader of a campaign result must do. The rules were tried on EXP-0069's report and on four altered copies of its runs.

## Learned

- **A campaign's manifest says that every run completed even when runs are missing.** It counts the runs that were compared. Only the report's `gaps` says that something is missing.
- **IntelligenceOS leaves `info` records out of its newest record per subject.** With `info` for a good campaign and `inconclusive` for a bad one, an old bad one would stay for ever. So the proposal records every result as `info`.

## Checks

At `31d1eea`, in a clean checkout: `java tools/Chronos.java verify` (788 tests), `cargo fmt --check`, clippy, `cargo test --release` (935 passed, 1 ignored), `corpus-check` (6 of 6). Linux x86_64, JDK 25, Rust 1.97.0.
Not run: GitHub's checks (no job starts, because of the account's billing), macOS, Windows, the window walkthrough, the regeneration of every dataset.

## Next

The owner decides about pull request 6, pull requests 2 and 4, and the billing. Then part 2a.

## AI assistance

Claude did this work and wrote this entry. Nobody has reviewed it.

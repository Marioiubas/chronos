---
title: "2026-12-22 — ComputeMesh 1.3.0-rc.9: restarts counted when due"
type: journal
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# 2026-12-22 — ComputeMesh 1.3.0-rc.9: restarts counted when due

## Goal

Build the rc.9 model of
[ADR-0062](../05-decisions/0062-computemesh-1.3.0-rc.9-model.md) on a branch of its
own from `0192178`, as the owner chose, without changing any earlier prediction.

## Done

- The pin `computemesh-1.3.0-rc.9`, the check `s3c-restart-bound`, and
  `rust/differential/rc9/` (rc.7's 16 scenarios renamed, plus three).
- Six new tests. One puts CM13-04, CM13-05 and CM13-06 back and requires the check to
  fail each time.

## Verification

Linux x86_64, Rust 1.97.0, on this change over `0192178`:

| Command (in `rust/`) | Result |
|---|---|
| `cargo test --release` | 661 unit tests passed, 1 ignored; 82 parity tests passed |
| `cargo fmt --check`, `cargo clippy --release --all-targets -- -D warnings` | clean |
| `chronos predict … runs=20` for the 64 earlier scenarios, against a build of `0192178` | 64 of 64 byte-identical |

The unit and parity test binaries were run side by side rather than through one
`cargo test` command. The Java code is untouched and `verify` was not run for it.

## Learned

A check that skips a state says nothing about it. `s3b` held on every rc.7 run partly
because it only ever looked at a service whose replicas were all running. The states
rc.9's documentation is about had never been judged.

## AI assistance

Written by Claude Code. The student should be able to explain why the bound needs two
levels, and why `due` must be read from the trace rather than from `restarts`.

## Later the same day: the Linux campaign

[EXP-0063](../06-experiments/EXP-0063-computemesh-1.3.0-rc.9-linux-campaign.md) compares
190 real runs in CI with the predictions. The first CI run was discarded: its clean-up
step killed its own log writer.

## Next

macOS runs on the owner's machine, and an independent review of the model and harness.

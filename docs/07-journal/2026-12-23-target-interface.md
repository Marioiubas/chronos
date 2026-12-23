---
title: "2026-12-23 — One interface for both targets"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — One interface for both targets

[ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md), P2.

- **Built.** `rust/src/target/`: the trait, the list of targets, and one file each for Raft and ComputeMesh. The matches on
  a model in six other files are gone. `observation-check FILE` is new.
- **Moved, not rewritten.** The runs, the identity fields and the reductions are the old code in new files.
- **Checked.** The builds before (`2cdb135`) and after ran 1,070 commands side by side: 227 `scenario`, 282 `predict`, 227
  `minimize`, 5 `explore` and 329 `compare`. Exit status, printed text and 2,719 files were the same, but for the build's own
  revision and source digest and the digests that follow from them.
- **Not checked.** Whether the interface fits a system nobody has modelled. A made-up one in the tests tries only
  the formats.
- **To explain.** Why Raft has no `Predictable`: `predict` compares a model with a real system, and Raft here is only
  a model.

AI assistance: Claude wrote the code, the tests and this entry.

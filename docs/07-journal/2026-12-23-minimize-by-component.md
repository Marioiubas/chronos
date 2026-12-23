---
title: "2026-12-23 — Minimizing by component"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — Minimizing by component

[ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md), P3.

- **Built.** `minimize passes=2` for ComputeMesh, in `rust/src/target/components.rs`.
- **Measured.** The enlarged C1-1 went from 14 events and three replicas to 6 events and one replica. Its hold went from
  56 ticks to 42, where the first pass gave 94 ([EXP-0071](../06-experiments/EXP-0071-minimize-by-component.md)).
- **A test of mine was wrong.** A stand-in failure did not need any job, and the search removed the job. I had expected
  it to stay.
- **To explain.** Why a hold moves only as a whole: moving its start alone gives a longer hold, which still fails but
  tells a less likely story.

AI assistance: Claude wrote the code, the tests and this entry.

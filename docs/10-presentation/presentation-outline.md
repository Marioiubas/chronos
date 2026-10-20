---
title: "University presentation outline"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# University presentation outline

## Current foundation demonstration

1. State the question: how can we reproduce concurrent-looking events without real
   timing races? Show the current scope and admit that Raft/networking are future work.
2. Sketch the current UML and map interfaces, values, composition, and encapsulation.
3. Predict the three-line ordering demo by hand, then run it.
4. Show equal-time insertion order and nested enqueue tests.
5. Explain failure freeze and bounded zero-time event generation.
6. Open one ADR and one experiment record to show rationale and evidence.
7. Explain the next milestone without claiming it already exists.

## Additions now available (headless)

- **Five-node transport (v0.2):** predict the flood trace by hand, then run it.
- **Seeded variability (v0.2.1):** run with the same seed twice and get identical
  traces; change the seed and get a different one.
- **Raft elections (v0.3):** walk through the `raft` trace, covering three
  candidates, the term-1 winner, the leader crash, and the term-2 re-election. Show
  the `invariants=ok` summary and one monitor test with a fabricated violation.

## Later presentation additions

After implemented and verified: replication under partitions; the Swing/AWT
laboratory; replay with a known seed and revision. Add only verified
features to the live demonstration. Keep a known deterministic scenario and a
headless fallback for UI issues.

Include AI assistance disclosure required by the course. Show code the student can
explain and avoid presenting generated text as proof of understanding.

[Defense questions](defense-questions.md) · [Status](../01-project/status.md)

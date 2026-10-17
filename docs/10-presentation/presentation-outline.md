---
title: "University presentation outline"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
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

## Later presentation additions

After implemented and verified: five-node transport; term/election visualization;
replication under partitions; replay with a known seed/revision. Add only verified
features to the live demonstration. Keep a known deterministic scenario and a
headless fallback for UI issues.

Include AI assistance disclosure required by the course. Show code the student can
explain and avoid presenting generated text as proof of understanding.

[Defense questions](defense-questions.md) · [Status](../01-project/status.md)

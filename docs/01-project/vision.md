---
title: "Vision and boundaries"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Vision and boundaries

Build a small, understandable simulation engine first. Later use it to explore how
virtual computers communicate, elect leaders, replicate logs, and respond to faults.
A Swing/AWT laboratory should make those behaviors inspectable rather than conceal them.

The student should be able to explain the design, derive each important invariant,
trace an event by hand, and reproduce an experiment. Portfolio value comes from
correctness evidence and clear communication as much as visual presentation.

The eventual demonstration is a five-node cluster: elect a leader, inject a crash or
partition, inspect messages and terms, then replay an identical scenario. This is a
future goal. A restarted deterministic run precedes any true rewind or branching replay.

The system models a network inside one process. It does not initially connect actual
machines, simulate Byzantine behavior, or provide production durability. University
rules on Java version, dependencies, AI assistance, and presentation scope remain
[open questions](../08-research/open-questions.md).

See [v0.1 scope](v0.1-scope.md), [roadmap](roadmap.md), and [OOP objectives](../03-java-oop/learning-objectives.md).

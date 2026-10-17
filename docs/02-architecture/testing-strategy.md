---
title: "Testing and evidence strategy"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Testing and evidence strategy

Test observable contracts, not private implementation details. The explicit standard-Java test runner executes
headlessly through `java tools/Chronos.java test`. Checks always execute without `-ea`. Test methods use fixed inputs and no sleep assertions.

## Foundation checks

- Time and ordering: out-of-order enqueue, equal-time FIFO, nested same-tick enqueue,
  one-event stepping, and empty queue behavior.
- Validation: negative ticks, past scheduling, null inputs, and invalid event budgets.
- Failure containment: callback failure propagation/freeze and recursive advancement.
- Termination control: self-rescheduling zero-time loop stopped at an event budget.
- Reproducibility: repeated scenario traces and a repeated console demo.
- Numeric edges: tick comparison up to `Long.MAX_VALUE` without overflow.

Tests register their cases explicitly through `cases()`. The
[runner](../../src/test/java/chronos/testing/TestRunner.java) reports each pass/failure
and exits nonzero on failure or zero registered tests. The small
[check helper](../../src/test/java/chronos/testing/TestSupport.java) uses explicit
`AssertionError` checks, exception type checks, and identity checks. It does not
depend on the JVM assertion flag or a testing library.

Tests live in [scheduler tests](../../src/test/java/chronos/simulation/DeterministicSchedulerTest.java)
and [time tests](../../src/test/java/chronos/core/SimTimeTest.java). See
[verification evidence](../01-project/verification.md) for actual executions.

## Future staged checks

v0.2: transport schedules delivery exactly once or records a defined drop; stable
node iteration; seeded trace identity; directed partitions; explicit stop rule.
v0.3: term monotonicity, one vote per term, stale message handling, split votes,
and stale timeout suppression. v0.4: log matching, leader completeness, apply safety,
majority commit, recovery state, divergent logs, and partition healing.

The utility compiles tests against only main classes and the JDK. It packages a
standalone JAR and verifies its expected/repeated output in separate JVM runs.

Finite tests increase confidence; they do not prove Raft correct for every execution.
Property-based or bounded state-space checks may be added once state/events are
explicit, and must identify bounds. Throughput benchmarks are later work and must
not be inferred from passing unit tests or download/build wall time.

CI should execute the same local foundation checks and expose reports. A workflow
file existing is not evidence of a successful hosted CI run.

---
title: "Testing and evidence strategy"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Testing and evidence strategy

Test observable contracts, not private implementation details. The explicit standard-Java test runner executes
headlessly through `java tools/Chronos.java test`. Checks always execute without `-ea`. Test methods use fixed inputs and no sleep assertions.

## Foundation checks

- Time and ordering: out-of-order enqueue, equal-time FIFO, nested same-tick enqueue,
  one-event stepping, and empty queue behavior.
- Validation: negative ticks, past scheduling, null inputs, and invalid event budgets.
- Failure containment: callback failure propagation/freeze (including an undeclared
  checked exception) and recursive advancement.
- Termination control: self-rescheduling zero-time loop stopped at an event budget;
  a finite queue shows exactly `maxEvents` events run before the stop.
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

## Network checks (v0.2, implemented)

Tests in `NodeIdTest`, `NetworkValuesTest`, `TopologyTest`, `TraceFormatTest`,
`SimulatedNetworkTest`, and `FloodScenarioTest` cover proposal items A1–A19:
- value validation;
- sorted, defensively copied topology;
- delivery exactly once at `sentAt + latency`;
- per-link and cross-sender same-tick order;
- sent-then-dropped for missing links;
- explicit failure for invalid sends;
- conservation (every send has one outcome) and causality;
- callback-scoped contexts and failure freeze;
- event budget on endless ping-pong;
- immutable snapshots and repeatable traces.

`verify` compares the packaged flood demo with a fixture predicted by hand (A20).
[EXP-0006](../06-experiments/EXP-0006-network-mutation-probe.md) records the
mutation probe (A21).

## Seeded-variability checks (v0.2.1, implemented)

`SplitMix64Test` and `SeededNetworkTest` cover:
- published reference outputs;
- bounded-draw range and rough uniformity;
- rejection sampling for a huge bound;
- keyed-stream independence;
- `FIXED` making zero draws;
- jitter bounds, loss extremes, loss rate, and the draw count;
- seed sensitivity, cross-link independence, and same-link reordering;
- same-tick send order.

Two techniques are worth reusing:
- **Independent oracle.** `outcomesMatchAnIndependentReplayOfTheDrawRules`
  re-implements the written ADR rules in the test and compares every outcome.
- **Forced boundary.** The loss threshold is set to an actual draw, so `<` versus
  `<=` is detectable.

The seeded packaged demo is a recorded **golden master**: it detects change but
does not explain it. Details are in
[EXP-0007](../06-experiments/EXP-0007-seeded-variability.md).

## Election checks (v0.3, implemented)

- **Engine:** horizon runs; timer supersede, cancel, and periodic restart; stale
  firings are not traced; per-node streams; observation order; crash effects.
- **Raft, scripted peers** (`RaftNodeTest`): one real node faces hand-written
  messages, so each Figure 2 rule is tested alone:
  - one vote per term, stale terms, and the log-freshness rule;
  - step-down for a same-term leader or a higher term;
  - stale and duplicate votes;
  - majorities in odd **and even** clusters;
  - foreign bodies and non-members.
- **Raft, cluster runs** (`RaftClusterTest`): a stable leader over 10 seeds; split
  votes found by searching seeds, then resolved; safety under loss, jitter, and
  two crashes over 25 seeds.
- **Monitor** (`RaftValuesTest`): fabricated traces with exactly one violation
  each. A monitor that never reports anything proves nothing, so this shows it
  can fail.

Lesson from [EXP-0008](../06-experiments/EXP-0008-raft-elections.md): a majority
rule written with `>=` behaves correctly for 3 and 5 nodes and only fails for even
sizes. Choose test sizes that make off-by-one rules visible.

## Replication checks (v0.4, implemented)

- **Network faults** (`FaultsAndInputsTest`): recovery restarts a node and resumes
  delivery; partitions drop messages at delivery time and healing restores them;
  inputs reach live nodes and are traced, but not delivered, for down nodes; fault
  control is validated.
- **Raft, scripted peers** (`RaftNodeTest`), one rule per test:
  - the consistency check (gap, term mismatch);
  - conflict truncation that keeps matching entries, even when an older message
    arrives late;
  - follower commit bounded by the last entry the message vouches for;
  - refusal to truncate a committed entry;
  - the current-term commit rule through the no-op, including a stale-term
    acknowledgement that must not count;
  - back-off by one, never below `matchIndex + 1`;
  - batches of at most 16 entries, continued after each reply;
  - visible rejection by non-leaders;
  - recovery that keeps durable state and rebuilds the state machine.
- **Raft, cluster runs** (`RaftClusterTest`):
  - replication to every node over 5 seeds;
  - a recovered follower catching up;
  - a minority-side leader that cannot commit and is overwritten after healing
    (10 seeds);
  - safety under loss, jitter, crashes, recoveries, partitions, and commands to
    arbitrary nodes (25 seeds).
- **Monitor** (`RaftValuesTest`): fabricated traces and final logs, each with one
  state-machine, apply-order, log-matching, majority-storage, or
  leader-completeness violation.
- **Scenarios** (`ReplicationScenarioTest`, `PartitionScenarioTest`): convergence,
  commits while a follower is down, and the EXP-0002 properties over 10 seeds per
  placement. `CommandLineTest` checks that every invalid command line is rejected
  before anything runs.

Lessons from [EXP-0009](../06-experiments/EXP-0009-raft-replication.md): see its
mutation table. Scripted peers make one-tick timing exact, so a test can assert
"commit index is still 0 at t=12" and catch commit-rule slips that cluster runs
would hide.

The utility compiles tests against only main classes and the JDK. It packages a
standalone JAR and checks all seven demo runs, in separate JVM runs, against committed
fixtures under `src/test/fixtures/` (line endings normalized), twice each.

## Checking that tests can fail

A passing suite is weak evidence if it would also pass with a bug. The 2026-10-20
audit injected one deliberate defect at a time into a scratch copy (a manual
mutation probe) and checked that some test failed. That found an untested budget
off-by-one. Repeat the probe when a contract changes; record it as an experiment
([EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md)). It is an
audit technique, not part of `verify`, and a handful of mutants is not exhaustive.

Finite tests increase confidence; they do not prove Raft correct for every execution.
Property-based or bounded state-space checks may be added once state/events are
explicit, and must identify bounds. Throughput benchmarks are later work and must
not be inferred from passing unit tests or download/build wall time.

CI should execute the same local foundation checks and expose reports. A workflow
file existing is not evidence of a successful hosted CI run.

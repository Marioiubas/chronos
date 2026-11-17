---
title: "Code map"
type: reference
status: accepted
created: 2026-11-17
updated: 2026-11-17
tags: [chronos]
---

# Code map

Where each concept lives: the class, one test that pins its behaviour, and the
decision and experiment behind it ([ADR-0040](../05-decisions/0040-ready-to-defend.md)).
Classes are under `src/main/java/chronos/`, tests under `src/test/java/chronos/`,
and a test is named `Class.method` as the test runner prints it. The
[package rules](package-boundaries.md) say which package may see which;
`java tools/Chronos.java check-architecture` enforces them.

## The packages

| Package | Holds | Size (main) |
|---|---|---|
| `core` | `SimTime`, `NodeId`: values shared by every package but `chart` | 3 files |
| `simulation` | `DeterministicScheduler` (the one event loop), `SplitMix64` (seeded draws) | 3 files |
| `network` | `SimulatedNetwork`: nodes, links, delivery, timers, clocks, faults, inputs, the trace, and the control log | 17 files |
| `consensus` | `RaftNode` (one server), `RaftClient`, `RaftCluster` (wiring), `RaftInvariants` (the monitor), and the values they exchange | 65 files |
| `experiment` | Plans, the runner, metrics, timelines, result tables | 12 files |
| `visualization` | The headless laboratory: `LabSession`, scripts, the read model, the time axis | 11 files |
| `ui` | The Swing window; it sees `core` and `visualization` only | 8 files |
| `chart` | Bar and line charts; it sees no other chronos package | 5 files |
| `app` | The command line, the demos (scenarios), experiment commands, run files | 25 files |

## Concepts

| Concept | Where | Pinned by | Decided · measured |
|---|---|---|---|
| Logical time, total order of events | `simulation.DeterministicScheduler` | `DeterministicSchedulerTest.ordersByTimeThenInsertionSequence` | [ADR-0001](../05-decisions/0001-deterministic-event-loop.md) |
| Seeded randomness, one stream per consumer | `simulation.SplitMix64`; streams in `network.SimulatedNetwork` | `SeededNetworkTest.linkStreamIgnoresTrafficOnOtherLinks` | [ADR-0007](../05-decisions/0007-seeded-variability.md) |
| Delivery after a link's latency | `network.SimulatedNetwork`, `network.Topology` | `SimulatedNetworkTest.deliversOnceAtSendTimePlusLatency` | [ADR-0006](../05-decisions/0006-virtual-network-model.md) |
| Crashes, recovery, partitions, client input | `network.SimulatedNetwork` (`schedule…` controls) | `FaultsAndInputsTest.partitionsDropAtDeliveryTimeAndHealRestores` | [ADR-0009](../05-decisions/0009-replication-recovery-partitions.md) |
| The trace, one line per observation | `network.TraceEvent`, `network.TraceFormat` | `TraceFormatTest.rendersEachEventKindOnOneLine` | [ADR-0006](../05-decisions/0006-virtual-network-model.md) |
| Clocks that drift | `network.NodeClock` | `ClockTest.clockFaultsAreTracedValidatedAndOutliveCrashes` | [ADR-0024](../05-decisions/0024-lease-reads.md), [ADR-0029](../05-decisions/0029-clocks-continued.md) |
| Elections and votes | `consensus.RaftNode` | `RaftNodeTest.grantsAtMostOneVotePerTerm` | [ADR-0008](../05-decisions/0008-timers-and-raft-elections.md) |
| Log replication and the consistency check | `consensus.RaftNode`, `consensus.LogEntry` | `RaftNodeTest.followerChecksConsistencyBeforeAppending` | [ADR-0009](../05-decisions/0009-replication-recovery-partitions.md) |
| Commitment and the current-term rule | `consensus.RaftNode` | `RaftNodeTest.leaderCommitsEarlierTermsOnlyThroughItsNoop` | [ADR-0009](../05-decisions/0009-replication-recovery-partitions.md) · [EXP-0002](../06-experiments/EXP-0002-majority-partition.md) |
| The safety monitor | `consensus.RaftInvariants` | `RaftValuesTest.monitorReportsEachFabricatedViolation` | [ADR-0008](../05-decisions/0008-timers-and-raft-elections.md) |
| A cluster wired, and its setup as data | `consensus.RaftCluster`, `consensus.ClusterSetup` | `ClusterSetupTest.aClusterKeepsItsSetupAndIsBuiltAgainFromIt` | [ADR-0039](../05-decisions/0039-replayable-runs-from-files.md) |
| PreVote | `consensus.RaftNode`, `consensus.RaftConfig` | `RaftNodeTest.grantingAPreVoteChangesNothing` | [ADR-0012](../05-decisions/0012-prevote.md) · [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md) |
| CheckQuorum | `consensus.RaftNode` | `RaftNodeTest.leaderWithoutAMajorityOfRepliesStepsDownInItsTerm` | [ADR-0013](../05-decisions/0013-checkquorum.md) · [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md) |
| Clients, retries, and exactly once | `consensus.RaftClient`, `consensus.Sessions` | `ClientScenarioTest.exactlyOnceExecutesEveryCommandOnce` | [ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md) · [EXP-0020](../06-experiments/EXP-0020-client-retries.md) |
| Reads: local, ReadIndex, lease, serializable | `consensus.RaftNode`, `consensus.ReadMode`, `consensus.Reads` | `RaftValuesTest.readsAreJudgedAgainstAcknowledgedWrites`, `SerializableReadTest.anyServerAnswersAtOnceFromItsOwnState` | [ADR-0018](../05-decisions/0018-read-only-queries.md), [ADR-0024](../05-decisions/0024-lease-reads.md), [ADR-0035](../05-decisions/0035-servers-in-regions.md) · [EXP-0022](../06-experiments/EXP-0022-stale-reads.md), [EXP-0039](../06-experiments/EXP-0039-servers-in-regions.md) |
| Leadership transfer | `consensus.RaftNode`, `consensus.Transfers` | `HandoverScenarioTest.aTransferHandsOverWithinOneVoteRound` | [ADR-0019](../05-decisions/0019-leadership-transfer.md), [ADR-0033](../05-decisions/0033-automatic-transfer-target.md) |
| Snapshots | `consensus.Snapshot` | `CatchUpScenarioTest.withSnapshotsOneInstallReplacesThem` | [ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md) · [EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md) |
| Membership changes and joint consensus | `consensus.Membership` | `MembershipTest.additionCatchesUpThenAppendsAndCommitsItsConfiguration`, `JointConsensusTest.jointMajoritiesNeedBothHalves` | [ADR-0021](../05-decisions/0021-membership-changes.md), [ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md) · [EXP-0025](../06-experiments/EXP-0025-membership-changes.md) |
| Disks and the persistence rule | `consensus.Disk` | `DiskTest.aCrashLosesTheWritesNotYetSynced` | [ADR-0038](../05-decisions/0038-disks-and-lost-writes.md) · [EXP-0042](../06-experiments/EXP-0042-disks-and-lost-writes.md) |
| Experiment plans and the runner | `experiment.ExperimentPlan`, `experiment.ExperimentRunner` | `ExperimentRunnerTest.runsAreIndependentAndRepeatable` | [ADR-0011](../05-decisions/0011-experiment-runner.md) |
| Metrics and timelines | `experiment.RunMetrics`, `experiment.Metric`, `experiment.Timeline` | `TimelineTest.samplesAreTheStateAtTheEndOfEachTick` | [ADR-0011](../05-decisions/0011-experiment-runner.md), [ADR-0014](../05-decisions/0014-time-series-metrics.md) |
| The headless laboratory and its scripts | `visualization.LabSession`, `visualization.LabScript` | `LabSessionTest.replayingTheScriptReproducesTheTrace` | [ADR-0010](../05-decisions/0010-swing-laboratory.md) · [EXP-0010](../06-experiments/EXP-0010-laboratory.md) |
| The time axis | `visualization.TimeAxis`, `ui.TimeAxisCanvas` | `TimeAxisTest.theAxisAgreesWithTheViewAtEveryTick` | [ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md) · [EXP-0041](../06-experiments/EXP-0041-time-axis.md) |
| The window | `ui.LabWindow`, `ui.LabPanel`, `ui.LabController` | `LabControllerTest.refusalsBecomeMessagesNotExceptions` | [ADR-0010](../05-decisions/0010-swing-laboratory.md) |
| Charts | `chart.BarChart`, `chart.LineChart` | `BarChartTest.barsArePlacedAndScaledByValue` | [ADR-0011](../05-decisions/0011-experiment-runner.md) |
| Run files and replay | `network.Control`, `app.RunFile`, `app.RunCommands` | `RunFileTest.aFileReadBackReplaysToTheRecordedTrace` | [ADR-0039](../05-decisions/0039-replayable-runs-from-files.md) · [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md) |
| The command line and the demos | `app.ChronosApplication`, `app.ScenarioCatalog`, `app.*Scenario` | `CommandLineTest.invalidCommandLinesAreRejected` | [ADR-0011](../05-decisions/0011-experiment-runner.md) |

## Outside `src`

- `tools/Chronos.java`: the build, the tests, packaging, `verify`,
  `check-architecture` (the package rules), and `check-docs` (the vault's links
  and metadata). It is run from source with the JDK alone.
- `tools/LabWalkthrough.java`: drives the real window under a display (Xvfb in
  the cloud session).
- `src/test/fixtures/`: the golden traces, tables, scripts, and run files that
  `verify` compares the packaged program against.
- `docs/06-experiments/data/`: the committed plans and datasets, regenerated at
  each gate.

[Overview](overview.md) · [Package boundaries](package-boundaries.md) ·
[Core study path](../03-java-oop/core-study-path.md)

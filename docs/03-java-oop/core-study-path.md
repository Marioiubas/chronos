---
title: "Core study path"
type: reference
status: accepted
created: 2026-11-17
updated: 2026-11-17
tags: [chronos]
---

# Core study path

Twenty-one items to prepare a defense, chosen from the 120 of the
[study plan](study-plan.md) ([ADR-0040](../05-decisions/0040-ready-to-defend.md)).
They run from the engine to the latest milestone, each building on the ones
before. The full plan stays the reference: each item here names the plan item
it comes from, and the plan's own wording is the question.

**How to use an item.**
1. Explain it aloud, without notes, in your own words.
2. Run the command or read the code it names.
3. Check your explanation against the test that pins the behaviour.
4. Where an experiment measured it, say what the experiment found and what it
   does not show.

You can ask Claude for a session on "core item N". It asks the plan's
questions and follows up on your answers, but it does not judge your
understanding, and nothing in the vault records a session as mastery. The
[code map](../02-architecture/code-map.md) says where each concept lives, and
the [defense questions](../10-presentation/defense-questions.md) are the
examiner's side.

Commands assume `java tools/Chronos.java build` has been run from the
repository root.

## The engine

### 1. Values that cannot be wrong (plan item 1)
- **Explain:** why negative time is refused when the value is made, and how a
  queue breaks if its sort keys can change.
- **Read:** `core.SimTime`, `core.NodeId`.
- **Pinned by:** `SimTimeTest.rejectsNegativeTime`.

### 2. One event loop, one order (plan item 4)
- **Explain:** the order of events at one tick, including one queued from a
  callback at the same tick.
- **Read:** `simulation.DeterministicScheduler`.
- **Pinned by:** `DeterministicSchedulerTest.ordersByTimeThenInsertionSequence`
  and `nestedSameTickEventFollowsEventsAlreadyQueuedAtThatTick`.
- **Decided:** [ADR-0001](../05-decisions/0001-deterministic-event-loop.md).

### 3. Three kinds of failure (plan item 5)
- **Explain:** an exhausted budget, a failing callback, and an invalid argument,
  and why only the callback freezes the run.
- **Read:** `simulation.DeterministicScheduler`.
- **Pinned by:** `DeterministicSchedulerTest.budgetStopsZeroTimeLoopsAndAllowsContinuation`,
  `actionFailurePropagatesAndFreezesFurtherMutation`, and
  `validatesArgumentsBeforeQueueMutation`.

### 4. Seeded randomness (plan item 12)
- **Explain:** why each link has its own stream, and what would change if the
  whole network shared one.
- **Read:** `simulation.SplitMix64`; the link streams in
  `network.SimulatedNetwork`.
- **Pinned by:** `SeededNetworkTest.linkStreamIgnoresTrafficOnOtherLinks` and
  `sameSeedSameTraceDifferentSeedDifferentTrace`.
- **Decided:** [ADR-0007](../05-decisions/0007-seeded-variability.md).

## Raft

### 5. An election (plan item 13)
- **Explain:** from the trace, why n1 wins term 1 and every other vote request
  in that term is refused.
- **Run:** `java -jar build/chronos.jar raft`.
- **Read:** `consensus.RaftNode` (votes and the up-to-date rule).
- **Pinned by:** `RaftNodeTest.grantsAtMostOneVotePerTerm` and
  `refusesCandidatesWithLessUpToDateLogs`.
- **Decided:** [ADR-0008](../05-decisions/0008-timers-and-raft-elections.md).

### 6. Majorities (plan item 14)
- **Explain:** the majority of four servers, and why half of an even cluster can
  neither elect nor commit.
- **Read:** `consensus.Membership` (`isMajority`).
- **Pinned by:** `RaftNodeTest.halfOfAnEvenClusterIsNotAMajority` and
  `halfOfAnEvenClusterCannotCommit`.

### 7. Catching up after a crash (plan item 15)
- **Explain:** why a recovered follower's first `AppendEntries` succeeds at once,
  and why it applies its entries again from index 1.
- **Run:** `java -jar build/chronos.jar replicate`.
- **Pinned by:** `RaftNodeTest.followerChecksConsistencyBeforeAppending` and
  `recoveryKeepsDurableStateAndRebuildsTheStateMachine`.
- **Decided:** [ADR-0009](../05-decisions/0009-replication-recovery-partitions.md).

### 8. The current-term rule (plan item 16)
- **Explain:** why a leader must not commit an entry of an earlier term by
  counting copies, and what its no-op changes (the Raft paper's Figure 8).
- **Read:** `consensus.RaftNode` (how the leader advances its commit index).
- **Pinned by:** `RaftNodeTest.leaderCommitsEarlierTermsOnlyThroughItsNoop`.

### 9. A minority cannot commit (plan item 17)
- **Explain:** why an entry that disappears after a partition heals is not a
  safety violation, and what its leader's commit index was.
- **Run:** `java -jar build/chronos.jar partition minority-leader`.
- **Read:** `consensus.RaftInvariants` (the monitor).
- **Pinned by:** `RaftClusterTest.minorityLeaderCannotCommitAndIsOverwrittenAfterHealing`.
- **Measured:** [EXP-0002](../06-experiments/EXP-0002-majority-partition.md).

## The laboratory and experiments

### 10. The window and its headless twin (plan item 19)
- **Explain:** why pressing the same buttons at the same ticks gives the same
  trace, and why the step size does not matter.
- **Run:** `java -jar build/chronos.jar script src/test/fixtures/lab-session.script`.
- **Read:** `visualization.LabSession`; the `ui` package sees only its read
  model.
- **Pinned by:** `LabSessionTest.replayingTheScriptReproducesTheTrace` and
  `stepSizeDoesNotChangeTheRun`.
- **Decided:** [ADR-0010](../05-decisions/0010-swing-laboratory.md);
  **measured:** [EXP-0010](../06-experiments/EXP-0010-laboratory.md).

### 11. A metric is a definition (plan item 22)
- **Explain:** why "the term of the last observation" is a different, wrong
  definition of the final term, and which run shows the difference.
- **Read:** `experiment.RunMetrics`.
- **Pinned by:** `RunMetricsTest.finalTermIsTheHighestNotTheLastObserved`.
- **Decided:** [ADR-0011](../05-decisions/0011-experiment-runner.md).

### 12. Pre-registration (plan item 24)
- **Explain:** why hypotheses are committed before the held-out run, and why
  runs that did not converge are reported instead of dropped.
- **Read:** [EXP-0011](../06-experiments/EXP-0011-loss-and-elections.md).

## What the options buy, and what they cost

### 13. PreVote (plan item 25)
- **Explain:** why servers cut off with PreVote never raise their term, and why
  the leader's heartbeat after the heal returns them to follower in the same
  term.
- **Run:** `java -jar build/chronos.jar partition majority-leader prevote=on`, then
  without `prevote=on`.
- **Pinned by:** `RaftNodeTest.grantingAPreVoteChangesNothing` and
  `RaftClusterTest.preVoteStopsTheDisruptiveRejoin`.
- **Decided:** [ADR-0012](../05-decisions/0012-prevote.md); **measured:**
  [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md) and
  [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md).

### 14. CheckQuorum (plan item 28)
- **Explain:** why the check just after the cut still passes, and why some
  writes are lost and later ones refused.
- **Run:** `java -jar build/chronos.jar stale-leader prevote=on checkquorum=on`, then
  without `checkquorum=on`.
- **Pinned by:** `RaftNodeTest.leaderWithoutAMajorityOfRepliesStepsDownInItsTerm`
  and `RaftClusterTest.checkQuorumStepsDownACutOffLeader`.
- **Decided:** [ADR-0013](../05-decisions/0013-checkquorum.md); **measured:**
  [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md) and
  [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md).

### 15. A lost acknowledgement, and exactly once (plan items 37 and 38)
- **Explain:** why a command whose acknowledgement was lost runs twice for an
  at-least-once client, and how sessions make it run once.
- **Run:** `java -jar build/chronos.jar client at-least-once`, then
  `client exactly-once`.
- **Read:** `consensus.Sessions` and `consensus.RaftClient`.
- **Pinned by:** `ClientScenarioTest.atLeastOnceExecutesTheUnansweredCommandTwice`
  and `exactlyOnceExecutesEveryCommandOnce`.
- **Decided:** [ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md);
  **measured:** [EXP-0020](../06-experiments/EXP-0020-client-retries.md).

### 16. A stale read, and ReadIndex (plan items 43 and 44)
- **Explain:** why a cut-off leader still believes it leads and answers a stale
  value, and why a ReadIndex read waits.
- **Run:** `java -jar build/chronos.jar stale-read local`, then
  `stale-read read-index`.
- **Read:** `consensus.Reads` (the definition of a stale read).
- **Pinned by:** `StaleReadScenarioTest.theCutOffLeaderServesAStaleLocalRead` and
  `readIndexIsNeverStaleOverSeedsAndConfigurations`.
- **Decided:** [ADR-0018](../05-decisions/0018-read-only-queries.md);
  **measured:** [EXP-0022](../06-experiments/EXP-0022-stale-reads.md).

### 17. A snapshot (plan item 49)
- **Explain:** why a server far behind receives one snapshot instead of every
  entry, why it discards its own entries, and what the snapshot carries besides
  the values.
- **Run:** `java -jar build/chronos.jar catch-up snapshot=8`.
- **Read:** `consensus.Snapshot`.
- **Pinned by:** `CatchUpScenarioTest.withSnapshotsOneInstallReplacesThem`.
- **Decided:** [ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md);
  **measured:** [EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md).

### 18. Adding a server (plan item 52)
- **Explain:** why the leader first catches the new server up, and when it may
  append the configuration entry.
- **Run:** `java -jar build/chronos.jar membership add`.
- **Read:** `consensus.Membership`.
- **Pinned by:** `MembershipTest.additionCatchesUpThenAppendsAndCommitsItsConfiguration`.
- **Decided:** [ADR-0021](../05-decisions/0021-membership-changes.md);
  **measured:** [EXP-0025](../06-experiments/EXP-0025-membership-changes.md).

### 19. A lease, and the clock under it (plan items 63 and 65)
- **Explain:** how long a lease lasts and why it must end before another server
  can be elected, and why a lease needs a vote rule.
- **Run:** `java -jar build/chronos.jar drift lease 1000`, then `drift lease 100`.
- **Pinned by:** `LeaseReadTest.aMajorityEchoStartsALeaseThatAnswersAtOnceUntilItEnds`
  and `aLeaseNeedsAVoteRuleAndABoundOfAtLeastOne`.
- **Decided:** [ADR-0024](../05-decisions/0024-lease-reads.md); **measured:**
  [EXP-0028](../06-experiments/EXP-0028-lease-reads.md).

### 20. Persist before you answer (plan item 113)
- **Explain:** what a write costs when a server persists before it answers, and
  what a server that answers early forgets after a crash.
- **Run:** `java -jar build/chronos.jar power-loss writes`, then
  `power-loss writes persist=later`.
- **Read:** `consensus.Disk`.
- **Pinned by:** `DiskTest.aFollowerAnswersOnlyOnceItsWritesAreSynced` and
  `answeringEarlyForgetsWhatItAcknowledged`.
- **Decided:** [ADR-0038](../05-decisions/0038-disks-and-lost-writes.md);
  **measured:** [EXP-0042](../06-experiments/EXP-0042-disks-and-lost-writes.md).

### 21. Why replay works (plan item 119)
- **Explain:** by induction over executed events, why two networks built the
  same way and given the same calls in the same order record the same trace, and
  what would break it.
- **Run:** `java -jar build/chronos.jar replay src/test/fixtures/replicate-seed2.run`.
- **Read:** `network.Control`, `app.RunFile`.
- **Pinned by:** `RunFileTest.aFileReadBackReplaysToTheRecordedTrace` and
  `ControlLogTest.theGivenTickDecidesTheOrderWithinATick`.
- **Decided:** [ADR-0039](../05-decisions/0039-replayable-runs-from-files.md);
  **measured:** [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md).

[Study plan](study-plan.md) · [Code map](../02-architecture/code-map.md) ·
[Defense questions](../10-presentation/defense-questions.md)

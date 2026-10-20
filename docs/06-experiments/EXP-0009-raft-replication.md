---
title: "EXP-0009 — Raft replication and recovery: invariants and test strength"
type: experiment
status: verified
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# EXP-0009 — Raft replication and recovery: invariants and test strength

## Question and hypothesis

Does the v0.4 `RaftNode` ([ADR-0009](../05-decisions/0009-replication-recovery-partitions.md))
keep the Raft log invariants in every tested run, replicate and recover as
specified, and are the tests strong enough to notice single-edit defects?

- **H1 (safety):** no violation in any tested run. The checks are the election
  checks, state-machine safety, apply order, log matching, and end-of-run leader
  completeness. Runs include loss, jitter, crashes, recoveries, partitions, and
  commands to arbitrary nodes.
- **H2 (replication and recovery, conditional):** with latency 2, heartbeat 8,
  timeout [20, 40], and no loss, every command given to the leader reaches every
  node's log and state machine in order. A follower that crashes and recovers
  catches up, rebuilding its state machine from index 1.
- **H3 (test strength):** every non-equivalent mutant fails `test`.

## Method and controls

- **Scripted-peer tests** (`RaftNodeTest`): one real node facing hand-written
  messages with latency 1, so each rule is checked at an exact tick.
- **Cluster tests** (`RaftClusterTest`), 5 nodes:
  - replication over seeds 1–5;
  - crash and recovery of a follower;
  - a minority-side leader over seeds 1–10;
  - all faults combined over seeds 1–25 (jitter 3, loss 150‰, two crashes, two
    recoveries, a partition and heal, and 20 commands to rotating nodes,
    horizon 450).
- **Scenario tests and demos:** `replicate`, and `partition` with both placements
  (seeds 1–10 in tests; the 80-run sweep is
  [EXP-0002](EXP-0002-majority-partition.md)).
- **Monitor tests:** fabricated traces and final logs, each with exactly one
  violation.
- **Mutation probe:** 129 single-edit mutants plus a control copy:
  - 58 new v0.4 mutants: F1–F10 for network recovery, partitions, and inputs;
    V1–V32 for `RaftNode` replication, commit, apply, and recovery; I1–I8 for
    the monitors; K1–K8 for `RaftCluster`, the report, and the scenarios;
  - 71 earlier mutants (M, N, R, T, C) as a regression. C13 was retargeted from
    `sendHeartbeats` to `replicateToAll`, which replaced it.

## Reproducibility record

2026-10-20, Claude Code cloud session, Ubuntu 24.04.5 LTS, Linux 6.18 x86_64,
Eclipse Temurin 25.0.4.1+1. Clean revisions `beb036f` (first gate and full probe)
and `6e9483a` (survivor tests, re-probe, final gate). Commands: `java tools/Chronos.java verify`;
`java -jar build/chronos.jar replicate`. Probe harness: a scratch shell script.
For each mutant it copies the working tree, applies one `sed` edit, runs the
unmodified `java tools/Chronos.java test`, and re-runs survivors with `verify`.
`replicate.trace`: 528 lines, SHA-256 `dcf1ff89…aef6`.

## Observations

**`replicate` demo, checked by hand:**

- n1 leads term 1 from t=27. At t=60 it accepts `x=1`.
- n2 crashes at t=75. Its durable log at that moment is `[noop, x=1]`, and its
  vote is for n1.
- `y=2` (t=80) and `x=3` (t=90) commit with 4 of 5 members: n1 applies them at
  t=84 and t=94. Every AppendEntries to n2 is dropped as `node-down`.
- n2 recovers at t=120 with term 1, `votedFor=n1`, and its log, but with no
  leader, `commitIndex` 0, and an empty state machine.
- The next heartbeat (delivered at t=125, `prevLogIndex=2`, `prevLogTerm=1`)
  matches at once. n2 appends `y=2` and `x=3`, learns `leaderCommit=4`, and
  applies indexes 1–4 again from the start.
- Summary: `converged=yes invariants=ok`, and all five logs are
  `1:noop,1:x=1,1:y=2,1:x=3`.

**`raft` demo (re-recorded):** the same timeline as v0.3. Event, message, drop,
timer, and draw counts are identical. Vote requests now carry
`lastLogIndex=1, lastLogTerm=1` (the term-1 no-op), and n2's term-2 no-op commits
on the four survivors.

**H1 and H2:** all tests passed at `beb036f`. That is zero violations over every
cluster seed, the scenario seeds, the demos, and the 80 EXP-0002 runs.

**H3, mutation probe:**

| Revision | Mutants | Killed by `test` | Survivors |
|---|---|---|---|
| `beb036f` (120 cases) | 129 | 119 | R6, K4 (both equivalent); V8, V11, V22, I5, I7, K1, K3, K7 |
| `6e9483a` (124 cases) | 20 re-run: the survivors plus every I and K mutant | All non-equivalent ones | R6 (equivalent); K4 no longer applies |

Every `sed` edit applied; no mutant failed to compile; none was caught only by
`verify`. The eight non-equivalent survivors, and the test that now kills each:

| Mutant | Defect | Why it survived | New or extended test |
|---|---|---|---|
| V8 | Commit majority `>=` instead of `>` | Same in 3- and 5-node clusters | `halfOfAnEvenClusterCannotCommit` (2 of 4 copies) |
| V11 | A late, older success reply lowers `matchIndex` | No test reordered two successes | `leaderBacksOffOneEntryButNeverBelowMatch` now delays an older success before a stale failure |
| V22 | Recovery keeps the role | Only followers were recovered in tests | `recoveredLeaderReturnsAsAFollower` |
| I5 | Log monitor's majority `<` instead of `<=` | Same for 3 logs | A 4-log fixture with 2 copies |
| I7 | "Log holds entry" compares only the length | Every mismatching fixture log was also shorter | A fixture with a different entry at the applied index |
| K1 | `currentLeader` may return a crashed node | A crashed leader always had a newer successor | `currentLeaderIgnoresCrashedNodes` |
| K3 | `RaftCluster.violations` skips the final-log checks | Correct runs have no log violations | `violationsIncludeFinalLogChecks`, starting from an impossible durable state |
| K7 | The replication client always targets n1 | The default seed elects n1 | The scenario test loops over seeds that elect n1, n4, and n2 |

Equivalent mutants:
- **R6** (as in EXP-0007): the fixed-conditions shortcut only skips work.
- **K4**: `converged` checked both the commit index and the applied count. Since
  applied ≤ commit ≤ log length, the commit check was redundant, and it was
  removed in `6e9483a` instead of being tested.

## Analysis and limitations

H1 is supported for these runs. H2 is supported under the stated timing
assumptions. H3 is supported after one round: 127 of 127 non-equivalent mutants
are killed by `test`. The 119 killed at `beb036f` stay killed, because the only
later changes to main code are in `RaftInvariants`, `RaftCluster`, and
`RaftReport`, and every mutant of those files was re-run.

Lessons:
- **Even sizes again.** An off-by-one majority hides in odd-sized clusters, for
  commitment just as for votes (EXP-0008).
- **Reordering needs explicit fixtures.** Max-based monotonic updates
  (`matchIndex`) look redundant until two replies arrive out of order.
- **Test recovery of every role**, not only of followers.
- **A monitor that only ever sees correct runs is untested.** K3 needed an
  impossible starting state to show the combined check works.

Limits:
- Finite seeds are evidence, not proof.
- Liveness is shown only under the stated timing.
- Durable writes are atomic by assumption.
- No PreVote, so rejoining nodes can disrupt a leader (EXP-0002).
- The probe is a hand-written mutant set, not an exhaustive mutation tool.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | `beb036f` | H1/H2 supported; 8 non-equivalent survivors out of 129 mutants |
| 2026-10-20 | `6e9483a` | 4 tests added and 3 extended; all 8 killed; 127/127 non-equivalent mutants killed; R6 and K4 equivalent |

[Methodology](methodology.md) · [Raft invariants](../04-distributed-systems/raft-invariants.md)

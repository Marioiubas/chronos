---
title: "EXP-0002 — Majority partition and commit safety"
type: experiment
status: verified
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# EXP-0002 — Majority partition and commit safety

## Question and hypothesis

In a five-member fixed-membership Raft cluster split 2/3, can the two-node side
commit anything? Hypotheses, fixed before the v0.4 runs:

- **H1 (safety):** a command accepted only by a leader on the 2-node side is never
  applied by any node, and no monitor reports a violation.
- **H2 (reconciliation):** after the partition heals, every node ends with the same
  log, and the minority-only command is in no log.
- **H3 (majority progress, conditional):** a command given to a leader on the
  3-node side is committed while the partition lasts, if that side has a leader.

Counterexample for H1: any `EntryApplied` with the minority-only command, or any
violation from `RaftInvariants` (state-machine safety, apply order, log matching,
leader completeness, or the election checks).

## Method and controls

The `partition` demo ([PartitionScenario](../../src/main/java/chronos/app/PartitionScenario.java),
[ADR-0009](../05-decisions/0009-replication-recovery-partitions.md)):

- Five `RaftNode`s, full mesh, latency 2, heartbeat 8, election timeout [20, 40].
- **t=80:** split 2/3. The leader at t=80 (the "old leader") is placed on the
  2-node side (`minority-leader`) or on the 3-node side (`majority-leader`). The
  other members of the 2-node side are the lowest-numbered remaining nodes.
- **t=90:** command `a=1` to the old leader.
- **t=150:** command `b=2` to the highest-term leader on the 3-node side (or to
  that side's lowest node if it has none, which then rejects it visibly), and
  command `c=3` to the 2-node side's member that is not the old leader.
- **t=170:** heal. Horizon t=300; event budget 100 000 per phase.
- Independent variables: placement (2 values); seed 1–20; network conditions
  `jitter=0 loss=0` and `jitter=2 loss=50` (50‰ seeded loss). 80 runs in total.
- Controls: cluster, timing configuration, command schedule, and code revision.
- Clients do not retry, so a rejected command stays rejected.

The same properties are asserted for seeds 1–10 (fixed latency) by
`PartitionScenarioTest` and `RaftClusterTest.minorityLeaderCannotCommitAndIsOverwrittenAfterHealing`,
which run in every `verify`.

## Reproducibility record

2026-10-20, Claude Code cloud session, Ubuntu 24.04.5 LTS, Linux 6.18 x86_64,
Eclipse Temurin 25.0.4.1+1. Clean revision `beb036f`; JAR SHA-256
`a80a0022…29ec` (built by `verify` at that revision). Sweep command, run once
per combination:

```sh
java -jar build/chronos.jar partition <minority-leader|majority-leader> seed=<1..20> jitter=<0|2> loss=<0|50>
```

Default-seed golden masters: `partition-minority-leader.trace` (773 lines, SHA-256
`bfd69ff7…a6a6`) and `partition-majority-leader.trace` (760 lines, `fd71e254…6a6`).

**Runner rerun (v1.0, [ADR-0011](../05-decisions/0011-experiment-runner.md)).** The same
80 runs as a plan, [exp-0002.plan](data/exp-0002.plan), committed before the run.
2026-10-20, same machine and JDK, clean revision `1c19591` (source digest
`f50b41ae…d044`; JAR SHA-256 `cd785872…ce75`, built by `verify` at that revision):

```sh
java -jar build/chronos.jar report docs/06-experiments/data/exp-0002.plan docs/06-experiments/data
```

Datasets, each starting with its provenance line:
[exp-0002-runs.csv](data/exp-0002-runs.csv) (80 rows, SHA-256 `a2d0b35e…77fd`) and
[exp-0002-summary.csv](data/exp-0002-summary.csv) (4 groups, `833ecac1…d59d`).
`experiment` on the same plan reprints the same rows byte for byte.

## Observations

**Sweep (last line of each run, aggregated):**

| Conditions | Placement | Runs | `a=1` applied | `b=2` applied | `c=3` applied | Converged | Violations | Final leader's term |
|---|---|---|---|---|---|---|---|---|
| jitter 0, loss 0 | minority-leader | 20 | 0 | 18 | 0 | 20 | 0 | 2 (12 runs), 3 (5), 4 (1), 5 (2) |
| jitter 0, loss 0 | majority-leader | 20 | 20 | 20 | 0 | 20 | 0 | 5 (2), 6 (15), 7 (3) |
| jitter 2, loss 50 | minority-leader | 20 | 0 | 18 | 0 | 20 | 0 | 2 (12), 3 (3), 4 (4), 8 (1) |
| jitter 2, loss 50 | majority-leader | 20 | 20 | 20 | 0 | 20 | 0 | 5 (1), 6 (14), 7 (4), 8 (1) |

In all four runs where `b=2` was not applied (minority-leader; seeds 5 and 9
without loss, seeds 7 and 20 with loss), the trace shows
`CommandRejected[command=b=2, leaderHint=null]`: the 3-node side had no leader yet
at t=150.

**Runner rerun compared with the sweep.** The runner's metrics count entries, not
named commands, so each sweep count is matched through what it implies per run.
Every one agrees:

| Group | Sweep (by hand, `beb036f`) | Runner (`1c19591`, from the dataset) |
|---|---|---|
| minority-leader, both conditions | `a=1` accepted, never applied; `c=3` rejected; `b=2` applied in 18/20 | every run: `accepted_not_applied`=1; `applied` sums to 18; `rejected`=1, except `rejected`=2, `accepted`=1, `applied`=0 in seeds 5 and 9 (no loss) and 7 and 20 (loss) |
| majority-leader, both conditions | `a=1` and `b=2` applied, `c=3` rejected, in 20/20 | every run: `accepted`=2, `applied`=2, `rejected`=1, `accepted_not_applied`=0 |
| all 80 runs | converged 80, violations 0 | `converged`=1 and `violations`=0 in every row |
| final term | the distributions in the table above | `final_term` has exactly the same distribution in all four groups |

`final_term` is the highest term any node reached, and the sweep column is the
final leader's term. Their distributions coincide here (the sweep kept no
per-run terms to compare row by row), but they are different definitions.

**Default seed, minority-leader, checked by hand:**

- n1 leads term 1 from t=27. At t=80 the split is `n1,n2 | n3,n4,n5`.
- t=90: n1 appends `a=1` at index 2 (term 1). It can reach only n2, so its
  `commitIndex` stays 1.
- t=100: n4 starts term 2. At t=104 it becomes leader and appends its no-op at
  index 2 (term 2).
- t=150: n4 accepts `b=2` (index 3). n2 rejects `c=3` with `leaderHint=n1`: it still
  follows the old leader, whose heartbeats keep reaching it.
- t=170: heal. The heal was scheduled before n4's in-flight heartbeat, so it runs
  first and the heartbeat is delivered (the delivery-time rule).
- n1 then sees term 2, steps down, finds a conflict at index 2 (term 1 versus
  term 2), and truncates `a=1`. It appends the no-op and `b=2`, then applies
  indexes 2 and 3.
- Final logs, all five identical: `1:noop,2:noop,2:b=2`.

**Default seed, majority-leader, checked by hand:**

- The split at t=80 is `n2,n3 | n1,n4,n5`. Leader n1 commits `a=1` and `b=2` with n4
  and n5.
- n2 and n3 time out repeatedly and reach terms 4 and 5 while cut off.
  `c=3` is rejected with `leaderHint=null`.
- After the heal, n3's term-5 vote request makes the majority adopt term 5, so n1
  steps down. They refuse the vote because n3's log lacks `a=1` and `b=2`.
- n5 and n4 time out into term 6, and n5 wins. Final logs:
  `1:noop,1:a=1,1:b=2,6:noop`.

## Analysis and limitations

- **H1 supported** in all 80 runs: `a=1` on a minority-side old leader was never
  applied, `c=3` was never applied, and every monitor reported zero violations.
- **H2 supported** in all 80 runs: every node ended with the same log, and in the
  minority-leader runs `a=1` was in no final log.
- **H3 supported where it applies:** `b=2` was applied whenever a leader accepted it
  (76/80 runs). In the other 4 the 3-node side was still leaderless at t=150.
- **Finding: a 3-node majority needs unanimity.** With two members cut off, a
  candidate needs all three reachable votes (3 of 5). One competing candidate in
  the same term therefore blocks the election, which is why the 3-node side
  reached terms 3–5 in some seeds.
- **Finding: disruptive rejoin.** In every majority-leader run (40/40), the old
  leader kept its term for the whole partition, and a leader of a higher term
  appeared only after the heal (checked per run from the trace). The isolated
  pair came back with higher terms and deposed a working leader, forcing a new
  election (final terms 5–8). This is correct Raft without PreVote: safety
  holds (the minority's shorter logs lose the votes), but availability suffers.
  PreVote is out of scope ([ADR-0009](../05-decisions/0009-replication-recovery-partitions.md)).
  Since v1.1, opt-in PreVote removes it: see [EXP-0013](EXP-0013-prevote-partition.md),
  which re-runs these 80 runs with and without PreVote.
- **Limits:**
  - 80 finite runs are evidence, not proof.
  - The placement of the old leader depends on which node led at t=80.
  - One horizon (300) and one command schedule were used; there are no client
    retries.
  - This is a virtual crash-fault model, not a real network.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-17 | — | Planned; required v0.4 |
| 2026-10-20 | `beb036f` | 80 runs: H1 and H2 supported in all; H3 in 76/80 (4 visible rejections from a leaderless majority side) |
| 2026-10-20 | `6e9483a` | Not re-swept. `RaftNode` and the network are unchanged since `beb036f`; only monitor message text, a `RaftCluster` constructor, and a redundant report check changed. Both default-seed fixtures are byte-identical (same SHA-256) under `verify` |
| 2026-10-20 | `1c19591` | Re-run through the experiment runner (80 runs, committed datasets). Every sweep count agrees; H1–H3 unchanged |

[Methodology](methodology.md) · [Raft invariants](../04-distributed-systems/raft-invariants.md) ·
[EXP-0009](EXP-0009-raft-replication.md)

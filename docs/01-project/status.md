---
title: "Current implementation and verification status"
type: reference
status: verified
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current implementation and verification status

**Current configuration: pure Java, JDK-only.**
- v0.1 scheduler: complete.
- v0.2 virtual network: complete (fixed latency; seeded jitter and loss, v0.2.1).
- **v0.3 Raft elections and heartbeats: complete**, verified on Java 25 at
  `757d184` (2026-10-20).

Application, tests, build/package utility, architecture check, and vault checker use
only the standard JDK.

| Area | Current implementation | Observed verification (Temurin 25.0.4.1+1) |
|---|---|---|
| Scheduler | `(time, sequence)` order, bounded drain, `Throwable` freeze, `runUntil(horizon)` | Tests pass at `757d184` |
| Randomness | Project-owned `SplitMix64`; keyed streams per link and per node | Published vectors reproduced |
| Network | Topology, messages, seeded jitter/loss, named timers (generation tokens), `draw`, typed `Observation`s, crash-stop; trace schema 3 | A1–A20, seeded and facility tests passed |
| Raft (v0.3) | `RaftNode` elections and heartbeats; sealed `RaftMessage`; `LogPosition` freshness rule; `RaftState`; `RaftInvariants` | Scripted-peer, cluster, and monitor tests passed ([EXP-0008](../06-experiments/EXP-0008-raft-elections.md)) |
| Demos | `flood` (fixed or seeded), `raft` (election, leader crash, re-election), `ordering` | Four demos matched fixtures twice; Raft run checked by hand |
| Tests | Explicit runner, 89 registered cases | 89 passed, 0 failed; 71/71 non-equivalent mutants killed by `test` |
| Build tooling | `verify` = build, test, `check-architecture`, docs, demo fixtures | `verify` exit 0 at clean `757d184` |
| Architecture rules | Text-level check of `core`/`simulation`/`network`/`consensus` | 28 sources passed |
| GitHub | [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private | Work branch `claude/blissful-gates-63nq3i`, pushed under the user's standing authorization |
| Hosted CI | Foundation CI (Temurin 25) | Not running: account Actions spending-limit/payment block |
| Future | v0.4 log replication, recovery, partitions; v0.5 Swing/AWT; v1.0 experiments/replay | Not implemented |

## What v0.3 does

- **Election.** Five `RaftNode`s elect a leader with randomized timeouts drawn from
  each node's own keyed stream. They follow the Raft Figure 2 election rules:
  - higher-term step-down;
  - one vote per term, granted only to candidates whose logs are at least as up
    to date;
  - votes counted by distinct sender, for the current term only.
- **Heartbeats.** The leader sends empty heartbeats at once and then every
  interval. A candidate that sees a leader of its own term follows it. A leader
  that sees another leader of its term fails explicitly.
- **Faults.** Scenario control crashes the current leader, and the survivors elect
  a new one.
- **Monitoring.** Each node reports `RaftState` changes. `RaftInvariants` checks:
  one leader per term, non-decreasing terms, one vote per term, and majority
  support for every leader.

Design: [ADR-0008](../05-decisions/0008-timers-and-raft-elections.md).

## Not claimed

- No log replication, commitment, state machine, recovery, or dynamic partitions:
  those are v0.4.
- Heartbeats are accepted without the log-consistency check.
- Leader election is a liveness observation under stated timing assumptions; it
  is not guaranteed under loss.
- Finite seeded runs are evidence, not proofs.

Earlier evidence: [verification](verification.md) and experiments
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md) through
[EXP-0008](../06-experiments/EXP-0008-raft-elections.md).

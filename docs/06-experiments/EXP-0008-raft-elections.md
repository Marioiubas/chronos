---
title: "EXP-0008 — Raft elections: invariants, re-election, and test strength"
type: experiment
status: verified
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# EXP-0008 — Raft elections: invariants, re-election, and test strength

## Question and hypothesis

Does the v0.3 `RaftNode` ([ADR-0008](../05-decisions/0008-timers-and-raft-elections.md))
keep the election invariants in every tested run, and elect and re-elect leaders
under the stated timing assumptions? Hypotheses:

- **H1 (safety):** `RaftInvariants` reports no violation in any tested run, including
  runs with loss, jitter, and crashes. The invariants are one leader per term,
  non-decreasing terms, one vote per term, and leaders holding a majority.
- **H2 (liveness, conditional):** with latency 2, heartbeat 8, timeout [20, 40], and
  no loss, one leader is elected and no later election starts. After the leader
  crashes, the survivors elect a new leader in a higher term.
- **H3 (test strength):** every non-equivalent mutant fails `test`.

## Method and controls

- **Cluster tests:** 5 nodes on a full mesh.
  - Seeds 1–10 under fixed latency, run to t=400 (H2, stable leader).
  - Seeds 1–60 with a narrow timeout window [10, 11] and heartbeat 4, to provoke
    split votes.
  - Seeds 1–25 with jitter 3, loss 200‰, and two crashes, to test safety without
    any liveness promise.
- **Demo:** `raft` with seed 0: crash of the current leader at t=80, horizon t=160.
- **Scripted-peer tests:** one `RaftNode` facing hand-written messages, isolating
  each Figure 2 rule.
- **Monitor tests:** fabricated traces with exactly one violation each, showing the
  monitor can fail.
- **Mutation probe:** 35 v0.3 mutants (T1–T12 engine and network, C1–C23 Raft), plus
  the 37 earlier mutants as a regression.

## Reproducibility record

2026-10-20, Claude Code cloud session, Ubuntu 24.04.5 LTS, Linux 6.18 x86_64,
Eclipse Temurin 25.0.4.1+1. Final clean revision `757d184`. Commands:
`java tools/Chronos.java verify`; `java -jar build/chronos.jar raft`.
Raft golden master SHA-256: `f77793a4cf3ceb388b2ad0d9de55c8f3df14989db1bfa59d7fd79cd42917097b`
(335 lines).

## Observations

**Demo, checked by hand against the rules:**

- At t=23, n1 and n5 time out and both start term 1; n4 follows at t=24. That is
  three candidates in one term.
- n2 and n3 receive n1's request first and grant it. Every other request in
  term 1 is refused, because each voter has already voted (for itself or for n1).
- At t=27 n1 has 3 of 5 votes and becomes leader. Heartbeats every 8 ticks keep
  the others following.
- At t=80 n1 crashes. Requests and heartbeats addressed to it are later dropped
  as `node-down`.
- At t=100, 23 ticks after the last heartbeat reached them, n2 and n4 both start
  term 2. n3 and n5 vote for n2; n4 refuses, having voted for itself.
- At t=104 n2 becomes leader. Its first heartbeat turns n4 into a follower; n4
  keeps `votedFor=n4`, which is correct because a vote lasts the whole term.
- Summary line: `leaders=term1:n1,term2:n2 invariants=ok`.

**Results by hypothesis:**

- **H1:** zero violations in every cluster run (10 + 60 + 25 seeds), in the demo,
  and in a lossy demo variant. No run failed with "Two leaders in term".
- **H2:**
  - All 10 fixed-latency seeds elected exactly one leader, and no observed term
    exceeded that leader's term.
  - In the scenario test, the crashed leader was replaced in a higher term, and
    every survivor's last observed state followed the new leader.
  - At least one of the 60 narrow-window seeds produced a term with several
    candidates and no leader; a later term then elected a leader.

**H3, mutation probe:**

| Revision | Survivors of `test` | Notes |
|---|---|---|
| `2d6906d` (87 cases) | C8, C18, C21, R6 | C21 caught only by the golden master |
| `757d184` (89 cases) | R6 only | Added a 4-node majority test, a 2-of-4 monitor fixture, and a change-only observation property |

C8 (`>=` instead of `>` for the majority) and C18 (the monitor relaxed the same
way) behave correctly in 3- and 5-node clusters. They only fail in even-sized
clusters, where half the votes is a tie. All earlier mutants (M, N, R) stayed
killed.

## Analysis and limitations

H1 and H3 are supported for these runs. H2 is supported under the stated timing
assumptions only.

Limits:
- Finite seeds are evidence, not proof. Liveness is not claimed under loss.
- A heartbeat is accepted without the log-consistency check; that check arrives
  with replication in v0.4.
- Crash-stop has no recovery, so durable-state rules are untested until v0.4.
- The monitor sees only observed states. It relies on `RaftNode` reporting every
  change, which is now tested.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | `2d6906d` | H1/H2 supported; 3 non-equivalent survivors |
| 2026-10-20 | `757d184` | Control, C8, C18, and C21 re-probed: all three killed. Main code is identical to `2d6906d` (tests only added), so the 68 mutants killed there stay killed. In total, 71/71 non-equivalent mutants killed; R6 equivalent |

[Methodology](methodology.md) · [Raft invariants](../04-distributed-systems/raft-invariants.md)

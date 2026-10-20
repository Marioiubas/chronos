---
title: "Current implementation and verification status"
type: reference
status: verified
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current implementation and verification status

**Current configuration: pure Java, JDK-only. v0.1 complete; v0.2 virtual network
complete: fixed latency (`c92e786`) plus seeded jitter/loss (v0.2.1, verified on
Java 25 at `f36afa4`, 2026-10-20).** Application, tests, build/package utility,
architecture check, and vault checker use only the standard JDK.

| Area | Current implementation | Observed verification (Temurin 25.0.4.1+1) |
|---|---|---|
| Scheduler (v0.1) | `(time, sequence)` order, bounded drain, `Throwable` failure freeze | Unchanged since `5d7a3d2`; its tests pass at `f36afa4` |
| Core values | `SimTime` (+ `plus`), `NodeId` | Covered by tests; passed |
| Randomness (v0.2.1) | Project-owned `SplitMix64`; keyed per-link streams | Published vectors reproduced; 4×1000 outputs identical to JDK `SplittableRandom` (scratch) |
| Network (v0.2) | Immutable `Message`/`Link`/`Topology`; `NodeBehavior`/`NodeContext`; `SimulatedNetwork`; sealed `TraceEvent`; `TraceFormat` schema 2 | A1–A20 and seeded B-tests passed |
| Seeded conditions (v0.2.1) | `NetworkConditions(seed, jitter, loss)`; loss draw then jitter draw per linked send; `DropReason` | Matches an independent replay of the ADR-0007 rules ([EXP-0007](../06-experiments/EXP-0007-seeded-variability.md)) |
| Demo | `flood` (fixed or `seed=… jitter=… loss=…`); `ordering` (v0.1) | Three demos matched fixtures twice; fixed flood = hand prediction; seeded = recorded golden master checked by hand |
| Tests | Explicit runner, 60 registered cases | 60 passed, 0 failed; 37/37 non-equivalent mutants killed by `test` |
| Build tooling | `verify` = build, test, `check-architecture`, docs, demo fixtures | `verify` exit 0 at clean `f36afa4` |
| Architecture rules | Text-level check of `core`/`simulation`/`network`/`consensus` | 19 sources passed |
| Vault | Java file-link/metadata checker | See [verification](verification.md) for counts |
| GitHub | [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private | Work branch `claude/blissful-gates-63nq3i`, pushed under the user's standing authorization |
| Hosted CI | Foundation CI (Temurin 25) | Not running: account Actions spending-limit/payment block (run 5) |
| Future | Timers, crashes, Raft (v0.3+), Swing/AWT UI, replay | Not implemented |

## What v0.2 does

Five virtual nodes run inside one deterministic scheduler, with no threads or
sockets. They communicate only through immutable messages over a fixed directed
topology:
- Each send on an existing link is delivered exactly once at `sentAt + latency`
  (latency ≥ 1).
- Same-tick arrivals follow send order.
- A send on a missing link is observed as sent, then dropped.
- Nodes act only inside their own callbacks, through a context that cannot reach
  the scheduler or other nodes.
- Every run emits a `chronos-trace/1` text trace, identical across runs.

Design: [ADR-0006](../05-decisions/0006-virtual-network-model.md). Scope and
acceptance list: [v0.2 proposal](v0.2-proposal.md).

**v0.2.1** adds optional seeded variability
([ADR-0007](../05-decisions/0007-seeded-variability.md)). Every directed link has
its own SplitMix64 stream keyed by the seed and its endpoints. Each linked send
first draws for loss, then, if delivered, for jitter. Jitter can reorder a link's
messages. The header records the generator, seed, and conditions, and the footer
records the draw count.

## Not claimed

No timers, crashes, dynamic partitions, Raft, UI, persistence, or replay.
Statistical quality of the generator is only sanity-checked. Passing tests and mutation probes increase confidence for
the tested scenarios; they do not prove correctness for all executions. Verification
ran in a cloud session, not hosted CI.

Earlier evidence: v0.1 audit and Java 25 gate in [verification](verification.md),
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md), and the
[audit journal](../07-journal/2026-10-20-v0.1-audit.md).

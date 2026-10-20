---
title: "Current implementation and verification status"
type: reference
status: verified
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current implementation and verification status

**Current configuration: pure Java, JDK-only. v0.1 foundation complete; v0.2
virtual network implemented and verified on Java 25 at `c92e786` (2026-10-20).**
Application, tests, build/package utility, architecture check, and vault checker
use only the standard JDK.

| Area | Current implementation | Observed verification (Temurin 25.0.4.1+1) |
|---|---|---|
| Scheduler (v0.1) | `(time, sequence)` order, bounded drain, `Throwable` failure freeze | Unchanged since `5d7a3d2`; its tests pass at `c92e786` |
| Core values | `SimTime` (+ `plus`), `NodeId` | Covered by tests; passed |
| Network (v0.2) | Immutable `Message`/`Link`/`Topology`; `NodeBehavior`/`NodeContext`; `SimulatedNetwork`; sealed `TraceEvent`; `TraceFormat` | 27 new cases (A1–A20) passed |
| Demo | Default: five-node flood trace; `ordering` argument: v0.1 demo | Both matched committed fixtures twice; flood trace = hand prediction ([EXP-0005](../06-experiments/EXP-0005-five-node-flood-trace.md)) |
| Tests | Explicit runner, 42 registered cases | 42 passed, 0 failed; 25/25 injected mutants killed ([EXP-0006](../06-experiments/EXP-0006-network-mutation-probe.md)) |
| Build tooling | `verify` = build, test, `check-architecture`, docs, demo fixtures | `verify` exit 0 at clean `c92e786` |
| Architecture rules | Text-level check of `core`/`simulation`/`network`/`consensus` | 16 sources passed; 3 injected violations correctly rejected |
| Vault | Java file-link/metadata checker | See [verification](verification.md) for counts |
| GitHub | [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private | Branch `claude/blissful-gates-63nq3i` pushed at `6c17477`; later commits local until authorized |
| Hosted CI | Foundation CI (Temurin 25) | Not running: account Actions spending-limit/payment block (run 5) |
| Future | Timers, faults, seeded randomness, Raft, Swing/AWT UI, replay | Not implemented |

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

## Not claimed

No timers, crashes, message loss, random latency, partitions as faults, Raft, UI,
persistence, or replay. Passing tests and mutation probes increase confidence for
the tested scenarios; they do not prove correctness for all executions. Verification
ran in a cloud session, not hosted CI.

Earlier evidence: v0.1 audit and Java 25 gate in [verification](verification.md),
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md), and the
[audit journal](../07-journal/2026-10-20-v0.1-audit.md).

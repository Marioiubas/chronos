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
- v0.3 Raft elections and heartbeats: complete.
- v0.4 Raft log replication, recovery, partitions, and client commands: complete.
- **v0.5 Swing/AWT laboratory: complete**, verified on Java 25 (2026-10-20; final
  revision in [verification](verification.md)).

Application, tests, build/package utility, architecture check, and vault checker use
only the standard JDK.

| Area | Current implementation | Observed verification (Temurin 25.0.4.1+1) |
|---|---|---|
| Scheduler | `(time, sequence)` order, bounded drain, `Throwable` freeze, `runUntil(horizon)` | Tests pass at `6e9483a` |
| Randomness | Project-owned `SplitMix64`; keyed streams per link and per node | Published vectors reproduced |
| Network | Topology, messages, seeded jitter/loss, named timers, `draw`, typed `Observation`s; crash, **recovery**, **partitions** (delivery-time rule), **client input**; trace schema 4 | Facility, fault, and seeded tests passed |
| Raft | `RaftNode` (Figure 2 for fixed membership): elections, heartbeats, **replication** with consistency check and conflict-only truncation, current-term commit with a no-op, ordered apply, recovery, command rejection; `RaftCluster` wiring; `RaftInvariants` trace and final-log monitors | Scripted-peer, cluster, scenario, and monitor tests passed ([EXP-0009](../06-experiments/EXP-0009-raft-replication.md)) |
| Laboratory (v0.5) | `visualization`: `LabSession` (controls at the current tick, recorded), `LabScript` (`chronos-lab/1`), `ClusterView` read model; `ui`: Swing window that owns its components, controller without Swing | Parity, script, read-model, controller, and headless Swing tests; real window under Xvfb ([EXP-0010](../06-experiments/EXP-0010-laboratory.md)) |
| Demos and commands | `flood`, `raft`, `replicate`, `partition minority-leader\|majority-leader`, `ordering`; **`lab`**, **`script FILE`**, **`render FILE PNG`** | Eight packaged runs (including the `lab-session` script) matched fixtures twice |
| Experiments | [EXP-0002](../06-experiments/EXP-0002-majority-partition.md): 2/3 partition, 2 placements × 20 seeds × 2 network conditions | 80 runs, 0 violations; minority-only command never applied |
| Tests | Explicit runner, 153 registered cases | 153 passed, 0 failed; v0.5 probe in [EXP-0010](../06-experiments/EXP-0010-laboratory.md); v0.4: 127/127 ([EXP-0009](../06-experiments/EXP-0009-raft-replication.md)) |
| Build tooling | `verify` = build, test, `check-architecture`, docs, demo fixtures; `tools/LabWalkthrough.java` for a real display | `verify` exit 0 (see [verification](verification.md)) |
| Architecture rules | Deterministic rules for `core`/`simulation`/`network`/`consensus`/`visualization`; UI rules for `ui` | 42 deterministic and 6 UI sources passed; injected violations rejected |
| GitHub | [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private | Work branch `claude/blissful-gates-63nq3i`, pushed under the user's standing authorization |
| Hosted CI | Foundation CI (Temurin 25) | Not running: account Actions spending-limit/payment block |
| Future | v1.0 experiment runner, charts, presentation | Not implemented |

## What v0.5 does

- **One window** (`java -jar build/chronos.jar lab`):
  - nodes colored by status, messages moving along the links, and the
    partition cut drawn in red;
  - an inspector with the selected node's log;
  - the event log and the current script;
  - Step, +10, Play/Pause (one tick per timer firing), Rewind 10, Reset, Crash,
    Recover, Partition (selected nodes from the rest), Heal, Send to leader,
    and Send to selected.
- **Every control applies at the current tick and is recorded.** The script
  (setup, controls with ticks, end tick) replays headlessly to the identical
  trace (`script FILE`) or picture (`render FILE PNG`). Rewind re-executes the
  run up to an earlier tick.
- **Separation:** the window sees only immutable views and a controller, never
  Raft or network objects. Everything runs on the Event Dispatch Thread, and
  `check-architecture` enforces the boundary.

Design: [ADR-0010](../05-decisions/0010-swing-laboratory.md).

## What v0.4 does

- **Replication.**
  - Client commands reach a node as scenario input. A leader appends each one
    and replicates it with AppendEntries, at most 16 entries per message.
  - A follower accepts entries only after the consistency check on
    `prevLogIndex`/`prevLogTerm`. It truncates only a conflicting suffix, so a
    late or duplicated message never erases anything.
  - The leader backs off `nextIndex` one entry at a time, never below what the
    follower already matches.
- **Commitment.**
  - The leader commits the highest entry **of its current term** stored on a
    majority.
  - A new leader appends a `noop` entry, so entries from earlier terms commit
    through it.
  - Committed entries are applied in index order and observed as `EntryApplied`.
- **Faults.**
  - Recovery keeps term, vote, and log, and resets everything else; the state
    machine is rebuilt from index 1.
  - Partitions drop messages at delivery time.
  - Non-leaders reject commands visibly (`CommandRejected` with a leader hint).
- **Monitoring.** In addition to the v0.3 election checks, `RaftInvariants` checks:
  - state-machine safety (one entry per index, across nodes and incarnations);
  - apply order (1, 2, 3, … per incarnation);
  - log matching and leader completeness on the final logs.

Design: [ADR-0009](../05-decisions/0009-replication-recovery-partitions.md).

## Not claimed

- The laboratory has been run on a virtual display (Xvfb) only, not yet on a
  physical desktop. Its "timeline" is the event log plus rewind, not a graphical
  time axis.
- No PreVote or leadership transfer. A healed minority with higher terms deposes a
  working leader; this is observed and documented in EXP-0002.
- Fixed membership only. No snapshots, log compaction, linearizable reads, or
  client retries (so no exactly-once semantics).
- Durable writes are modeled as instantaneous and atomic; no disk faults.
- Leader election and convergence are liveness observations under the stated
  timing; finite seeded runs are evidence, not proofs.

Earlier evidence: [verification](verification.md) and experiments
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md) through
[EXP-0010](../06-experiments/EXP-0010-laboratory.md).

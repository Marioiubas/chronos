---
title: "Development journal"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-12-19
tags: [chronos]
---

# Development journal

Keep dated notes that distinguish intent, implementation, checks, findings, and next
steps. Append new evidence; preserve failed attempts. Record the student's own
explain-back observations separately from generated code explanations.

- [2026-10-17 — Foundation bootstrap](2026-10-17-foundation.md)
- [2026-10-17 — Pure Java conversion](2026-10-17-pure-java.md)
- [2026-10-20 — v0.1 foundation audit](2026-10-20-v0.1-audit.md)
- [2026-10-20 — v0.2 virtual network](2026-10-20-v0.2-network.md)
- [2026-10-20 — v0.2.1 seeded jitter and loss](2026-10-20-v0.2.1-seeded-variability.md)
- [2026-10-20 — v0.3 Raft elections and heartbeats](2026-10-20-v0.3-raft-elections.md)
- [2026-10-20 — v0.4 Raft replication, recovery, and partitions](2026-10-20-v0.4-replication.md)
- [2026-10-20 — v0.5 Swing/AWT laboratory](2026-10-20-v0.5-laboratory.md)
- [2026-10-20 — v1.0 experiment runner, charts, presentation](2026-10-20-v1.0-experiments.md)
- [2026-10-21 — v1.1 PreVote](2026-10-21-v1.1-prevote.md)
- [2026-10-21 — v1.2 CheckQuorum](2026-10-21-v1.2-checkquorum.md)
- [2026-10-21 — v1.3 time-series metrics](2026-10-21-v1.3-time-series.md)
- [2026-10-21 — v1.4 cluster size and Raft timing in plans](2026-10-21-v1.4-cluster-shapes.md)
- [2026-10-21 — v1.5 client retries with deduplication](2026-10-21-v1.5-client-retries.md)
- [2026-10-21 — v1.6 timing beyond the heartbeat ratio](2026-10-21-v1.6-latency.md)
- [2026-10-21 — v1.7 read-only queries with several clients](2026-10-21-v1.7-read-only-queries.md)
- [2026-10-21 — v1.8 leadership transfer](2026-10-21-v1.8-leadership-transfer.md)
- [2026-10-21 — v1.9 snapshots and log compaction](2026-10-21-v1.9-snapshots.md)
- [2026-10-21 — v1.10 membership changes](2026-10-21-v1.10-membership-changes.md)
- [2026-10-22 — v1.11 client features](2026-10-22-v1.11-client-features.md)
- [2026-10-22 — v1.12 session expiry](2026-10-22-v1.12-session-expiry.md)
- [2026-10-23 — v1.13 lease-based reads with clocks that drift](2026-10-23-v1.13-lease-reads.md)
- [2026-10-23 — v1.14 availability under message loss](2026-10-23-v1.14-confirmed-leader.md)
- [2026-10-23 — v1.15 membership controls in the laboratory](2026-10-23-v1.15-lab-membership.md)
- [2026-10-24 — v1.16 one probe round for many reads](2026-10-24-v1.16-one-round-for-many-reads.md)
- [2026-10-24 — v1.17 FIFO client order as an option](2026-10-24-v1.17-fifo-client-order.md)
- [2026-10-24 — v1.18 clocks, continued](2026-10-24-v1.18-clocks-continued.md)
- [2026-10-24 — v1.19 sessions, continued](2026-10-24-v1.19-sessions-continued.md)
- [2026-10-24 — v1.20 availability with client load](2026-10-24-v1.20-commands-that-commit.md)
- [2026-10-24 — v1.21 membership, continued](2026-10-24-v1.21-joint-consensus.md)
- [2026-10-27 — v1.22 transfers to an automatic target](2026-10-27-v1.22-automatic-transfer.md)
- [2026-10-27 — v1.23 message sizes and chunked snapshots](2026-10-27-v1.23-message-sizes.md)
- [2026-10-27 — v1.24 servers in regions and serializable reads](2026-10-27-v1.24-regions.md)
- [2026-11-03 — v1.25 reads that follow what a client has seen](2026-11-03-v1.25-read-back.md)
- [2026-11-04 — v1.26 a time axis in the laboratory](2026-11-04-v1.26-time-axis.md)
- [2026-11-04 — v1.27 disks and lost writes](2026-11-04-v1.27-disk-faults.md)
- [2026-11-10 — v1.28 replayable runs from files](2026-11-10-v1.28-run-files.md)
- [2026-11-17 — v1.29 ready to defend](2026-11-17-v1.29-ready-to-defend.md)
- [2026-12-14 — R1: the engine in Rust](2026-12-14-r1-rust-engine.md)
- [2026-12-14 — R2: the network and the flood in Rust](2026-12-14-r2-rust-network.md)
- [2026-12-14 — R3: Raft elections in Rust](2026-12-14-r3-rust-raft.md)
- [2026-12-14 — R4: replication and partitions in Rust](2026-12-14-r4-rust-replication.md)
- [2026-12-14 — R5: PreVote and CheckQuorum in Rust](2026-12-14-r5-rust-prevote-checkquorum.md)
- [2026-12-14 — R6: clients on the network in Rust](2026-12-14-r6-rust-clients.md)
- [2026-12-14 — R7: reads at the leader in Rust](2026-12-14-r7-rust-reads.md)
- [2026-12-14 — R8: leadership transfer in Rust](2026-12-14-r8-rust-transfer.md)
- [2026-12-14 — R9: snapshots and log compaction in Rust](2026-12-14-r9-rust-snapshots.md)
- [2026-12-15 — R10: membership changes in Rust](2026-12-15-r10-rust-membership.md)
- [2026-12-15 — R11: client features in Rust](2026-12-15-r11-rust-client-features.md)
- [2026-12-15 — R12: session expiry in Rust](2026-12-15-r12-rust-session-expiry.md)
- [2026-12-16 — R13: lease reads in Rust](2026-12-16-r13-rust-lease-reads.md)
- [2026-12-17 — R14: one probe round for many reads in Rust](2026-12-17-r14-rust-batched-reads.md)
- [2026-12-17 — R15: FIFO client order in Rust](2026-12-17-r15-rust-fifo-order.md)
- [2026-12-17 — R16: sessions, continued, in Rust](2026-12-17-r16-rust-sessions-continued.md)
- [2026-12-17 — R17: catching up ahead and joint consensus in Rust](2026-12-17-r17-rust-joint-consensus.md)
- [2026-12-17 — R18: transfers to an automatic target in Rust](2026-12-17-r18-rust-automatic-transfer.md)
- [2026-12-17 — R19: message sizes and chunked snapshots in Rust](2026-12-17-r19-rust-chunked-snapshots.md)
- [2026-12-17 — R20: serializable reads in Rust](2026-12-17-r20-rust-serializable-reads.md)
- [2026-12-17 — R21: reads that follow what a client has seen, in Rust](2026-12-17-r21-rust-reads-that-follow-what-a-client-has-seen.md)
- [2026-12-17 — R22: disk faults in Rust](2026-12-17-r22-rust-disk-faults.md)
- [2026-12-17 — R23: the experiment runner in Rust](2026-12-17-r23-rust-experiment-runner.md)
- [2026-12-17 — R24: lab scripts in Rust](2026-12-17-r24-rust-lab-scripts.md)
- [2026-12-17 — R25: the time axis in Rust](2026-12-17-r25-rust-time-axis.md)
- [2026-12-18 — R26: deterministic charts and scientific provenance in Rust](2026-12-18-r26-rust-charts-and-provenance.md)
- [2026-12-18 — R27: run files in Rust](2026-12-18-r27-rust-run-files.md)
- [2026-12-19 — R28: render and a terminal laboratory in Rust](2026-12-19-r28-rust-render-and-lab.md)
- [2026-12-19 — I1: the IntelligenceOS integration plan](2026-12-19-i1-intelligenceos-integration-plan.md)
- [2026-12-20 — I2: a scenario file and JSON trace and invariant reports](2026-12-20-i2-scenario-interface-and-reports.md)
- [2026-12-20 — I3: a ComputeMesh 1.2.1 model with its invariants and hypotheses](2026-12-20-i3-computemesh-model.md)
- [2026-12-20 — I4: CodeProof acceptance reports and regression contracts](2026-12-20-i4-codeproof-acceptance.md)
- [2026-12-20 — I5: bounded fault exploration, minimization, and a fault benchmark suite](2026-12-20-i5-fault-exploration.md)

[Journal template](../90-templates/journal-template.md) ·
[Current handoff](../99-claude/session-handoff.md)

---
title: "Distributed-system and failure model"
type: reference
status: planned
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Distributed-system and failure model

This is the target model for v0.2 onward. **Implemented in v0.2:** fixed membership,
one process, delivery only by scheduled messages, static directed links with fixed
latency, and sends on missing links recorded as drops
([ADR-0006](../05-decisions/0006-virtual-network-model.md)). **Implemented in v0.2.1:**
seeded per-link loss and jitter; jitter can reorder messages on a link
([ADR-0007](../05-decisions/0007-seeded-variability.md)). **Implemented in v0.3:**
crash-stop as scheduled scenario control. A crashed node never acts again, and
later deliveries to it are dropped. Its in-flight sends still arrive
([ADR-0008](../05-decisions/0008-timers-and-raft-elections.md)). Dynamic partitions
and recovery remain planned for v0.4.

A finite fixed-membership cluster executes inside a single process. Logical nodes
communicate only by scheduled message delivery. Transport can eventually delay,
drop, reorder, and partition directed links. Delivery order is an explicit scenario
outcome, not an operating-system race. Byzantine/corrupt-message behavior is excluded.

A crashed node stops processing. Recovery restores modeled durable term/vote/log
state but resets explicitly defined volatile state. Persistent storage modeling must
precede recovery claims. Disk flush latency, real process crashes, and power-loss
semantics are separate from virtual node crashes.

Safety and liveness need different evidence. Arbitrary delay/partition cannot justify
a promise of eventual leader election. Liveness experiments must state eventual
connectivity, bounded-delay/timing assumptions, and an available majority. Timing
parameters affect availability; safety should not depend on a perfectly accurate
failure detector.

A minority partition may retain a node that believes it is leader. Therefore “only
one leader in the entire cluster at every time” is not a correct invariant. Raft's
election safety is at most one elected leader **per term** under its protocol/model.
Different terms can coexist across a partition while commitment remains majority-gated.

See [Raft invariants](raft-invariants.md), [development gates](raft-roadmap.md), and
[primary Raft source](../08-research/sources.md). Fixed membership is the first scope;
membership change and Byzantine consensus remain deferred.

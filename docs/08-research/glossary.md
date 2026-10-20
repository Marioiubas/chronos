---
title: "Working glossary"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Working glossary

| Term | Meaning in Chronos |
|---|---|
| Logical tick | Unit of simulated time; still dimensionless in v0.2 |
| Virtual node | A `NodeId` plus its own `NodeBehavior`; no thread, socket, or shared state |
| Topology | Fixed membership and directed links, each with a fixed latency in ticks |
| Latency | Ticks between a send and its delivery on one link; at least 1 in v0.2 |
| Drop | A send on a missing link: recorded as sent, then dropped, never delivered |
| Node context | A node's capability object: identity, time, neighbors, send, valid only in its callbacks |
| Discrete event | Action scheduled at a logical time with deterministic tie order |
| Insertion sequence | Monotonic scheduler-local tie breaker |
| Determinism | Same ordered inputs and deterministic behavior yield the same trace |
| Seed | Initial RNG input; insufficient alone without generator/code/draw order |
| Keyed stream | A SplitMix64 stream derived from the seed plus keys (for example a link's endpoints), independent of other streams |
| Jitter | Seeded extra latency in `[0, maxJitterTicks]` added per delivered message |
| Golden master | A recorded expected output: detects change, but does not by itself prove the output correct |
| Horizon run | Run all events up to a time, then set the clock to it; the stop rule for runs that never idle |
| Timer generation | Number tagging each timer start; firings with an older number are stale and ignored |
| Crash-stop | A node stops for good at a scheduled time; deliveries to it are dropped (recovery is v0.4) |
| Election timeout | Randomized follower wait before becoming a candidate; drawn from the node's own stream |
| Heartbeat | An empty AppendEntries a leader sends periodically to suppress elections |
| Scenario | Initial state, configuration, commands, faults, randomness, and stop rule |
| Trace | Ordered observations (`chronos-trace/1` lines in v0.2); comparable across reruns, not persisted replay |
| Replay | Reconstructing a run from recorded deterministic inputs; future work |
| Time travel | Restoring an earlier state or reconstructing it; future work beyond basic replay |
| Term | Raft's logical election epoch, distinct from simulation time |
| Quorum | Majority of fixed cluster membership in the initial Raft model |
| Safety | Something invalid never happens under the model |
| Liveness | Useful progress eventually occurs under explicitly stated assumptions |
| Partition | Loss of selected directed communication paths |
| Durable state | State retained by the modeled crash/recovery boundary |

[Engine contract](../02-architecture/deterministic-engine.md) ·
[System model](../04-distributed-systems/system-model.md)

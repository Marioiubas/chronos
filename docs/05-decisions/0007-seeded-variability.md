---
title: "ADR-0007 — Seeded latency jitter and message loss"
type: adr
status: accepted
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# ADR-0007 — Seeded latency jitter and message loss

## Context

The roadmap's v0.2 row is "fixed **then seeded** latency". ADR-0006 delivered fixed
latency. The user has since authorized autonomous progress through the roadmap,
including pushing the work branch.

Randomness must not break reproducibility. CLAUDE.md requires that it be seeded,
injected, and recorded, together with the generator's identity and the draw order.
v0.3 elections will need random timeouts, so the design must also leave room for
independent per-node streams.

## Decision

1. **Generator: SplitMix64, implemented in the project** (`chronos.simulation.SplitMix64`,
   identity `splitmix64`). Each draw is
   `state += 0x9E3779B97F4A7C15; z = mix(state)`, where `mix` uses the constants
   `0xBF58476D1CE4E5B9` and `0x94D049BB133111EB` with shifts 30/27/31. This is
   about fifteen lines the student can explain. Output depends only on our source,
   never on the JDK version.
2. **Bounded draws** use rejection sampling (as `java.util.Random` does), so
   `nextLong(bound)` has no modulo bias.
3. **Keyed streams.** `SplitMix64.stream(seed, keys…)` derives a seed by mixing
   each key in turn. Each **directed link** gets its own stream keyed by
   `(LINK_DOMAIN, from, to)`. A link's draws never depend on traffic elsewhere or
   on creation order. v0.3 will add a node domain for timers.
4. **Conditions.** `NetworkConditions(seed, maxJitterTicks, lossPerMille)` applies
   to every link. `NetworkConditions.FIXED` (0, 0, 0) makes **no draws** and
   reproduces v0.2 delivery exactly.
5. **Draw order** for a send on an existing link, on that link's stream:
   - first, if `lossPerMille > 0`, one draw `nextLong(1000) < lossPerMille` decides
     whether the message is lost;
   - then, if it is delivered and `maxJitterTicks > 0`, one draw
     `nextLong(maxJitterTicks + 1)` adds extra latency.

   Missing links make no draws. Delivery time is `sentAt + latency + extra`.
6. **Reordering is allowed.** With jitter, a later send on the same link can arrive
   first, as with datagrams; Raft must tolerate this. Same-tick arrivals still
   follow send order.
7. **Trace schema `chronos-trace/2`.** Drop lines end with a reason: `no-link` or
   `lost` (`DropReason`). A scenario header records `seed`, `jitter`, `loss`
   (per-mille), and `rng=splitmix64`. The footer records `draws=`, the total number
   of generator draws.
8. **Demo and fixtures.** `java -jar chronos.jar flood seed=42 jitter=3 loss=150`
   is the seeded demo. Its fixture is a recorded **golden master**: it was not
   predicted by hand. It detects unintended change; unit tests check its properties.
   The fixed flood fixture changes only in its header and footer, which is the
   schema bump.

## Alternatives

- **`java.util.Random`:** fully specified, but a weak 48-bit LCG, and banned by
  `check-architecture` as ambient randomness in simulation code.
- **`SplittableRandom`:** the same core algorithm (cross-checked: 4 seeds × 1000
  outputs identical), but its exact output is not a documented compatibility
  promise. Owning the code removes the risk.
- **`RandomGeneratorFactory` LXM generators:** specified, but harder to explain in
  a presentation.
- **One shared stream for the whole network:** simpler, but any new message
  anywhere shifts every later draw, so experiments would not be comparable.

## Consequences

- Experiments can vary the seed while holding everything else fixed.
- A seed alone is not a replay key: it must be paired with the source revision,
  configuration, generator identity, and schema. The header and footer carry most
  of this.
- Per-link FIFO is no longer guaranteed under jitter.
- The v0.2 fixed fixture changes only in its header and footer.

## Validation

- Published SplitMix64 vectors (seed 1234567: `6457827717110365317`,
  `3203168211198807973`, …) are reproduced in tests.
- Bounded draws stay in range and are roughly uniform.
- Streams are independent of creation order and of other links' traffic.
- `FIXED` makes zero draws; loss 1000‰ loses everything and loss 0 nothing.
- Jitter stays within bounds; the same seed gives the same trace and different
  seeds differ.
- A mutation probe and an experiment record complete the check.

## Relationships

Extends [ADR-0006](0006-virtual-network-model.md); respects
[ADR-0001](0001-deterministic-event-loop.md) and [ADR-0005](0005-jdk-only-project.md).
[Engine contract](../02-architecture/deterministic-engine.md) ·
[Open questions](../08-research/open-questions.md)

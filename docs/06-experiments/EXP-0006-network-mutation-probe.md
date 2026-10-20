---
title: "EXP-0006 — v0.2 network mutation probe"
type: experiment
status: verified
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# EXP-0006 — v0.2 network mutation probe

## Question and hypothesis

Does the test suite (`java tools/Chronos.java test`) detect a single injected defect
in each v0.2 network contract, while still detecting the v0.1 mutants from
[EXP-0004](EXP-0004-foundation-audit-mutation-probe.md)? Hypothesis: every mutant
makes at least one registered test fail, and an unmutated control passes.

## Method and controls

Same procedure as EXP-0004. Copy `src/` to scratch, apply one textual mutation, and
run the **unmodified** utility's `test` task.

| ID | Contract attacked | Mutation |
|---|---|---|
| N1 | Delivery at `sentAt + latency` | Deliver one tick early |
| N2 | Every send is observed | Do not record `Sent` |
| N3 | Linked sends are delivered | Drop when the link exists |
| N4 | Context only inside own callback | Remove the active-node check |
| N5 | Sorted neighbors | Neighbors in descending order |
| N6 | Ids 1, 2, 3, … | Never increment the id |
| N7 | `Delivered` before the callback | Record it after the callback |
| N8 | No shared behavior instances | Remove the identity check |
| N9 | Latency ≥ 1 | Allow latency 0 |
| N10 | No self-addressed message | Remove the check |
| N11 | Starts in ascending node order | Start in descending order |
| N12 | `plus` rejects negative deltas | Accept −1 |
| N13 | Missing link is observable | Do not record `Dropped` |
| N14 | Unknown destination rejected before any record | Remove the membership check |
| N15 | Flood never echoes to its sender | Forward to every neighbor |

## Reproducibility record

Executed 2026-10-20, Claude Code cloud session, Ubuntu 24.04.5 LTS, Linux 6.18 x86_64,
Eclipse Temurin 25.0.4.1+1.

## Observations

**Run 1 — working tree before `c92e786`, 41 cases:** control passed. N1–N14 killed.
**N15 survived** (41/41 passed): no unit test checked the "never forward back to
the sender" rule. Running the full `verify` on a mutant copy **did** catch it,
because the packaged demo then sent 12 messages instead of the predicted 8 and
differed from the fixture. A focused test,
`FloodScenarioTest.nodesNeverForwardBackToTheirFirstSender`, was added and fails
on N15.

**Run 2 — clean `c92e786`, 42 cases:** control passed 42/42. All 15 network
mutants and all 10 v0.1 mutants (M1–M10) were killed. M3 (no tie breaker) is now
detected by 4 tests instead of 1, because network ordering tests depend on
same-tick order. That reduces the single-test weakness noted in EXP-0004.

| Mutants | Run 1 | Run 2 (`c92e786`) |
|---|---|---|
| N1–N14 | killed | killed |
| N15 | **survived** `test`; killed by `verify` fixture | killed by `test` |
| M1–M10 | not probed | killed |

## Analysis and limitations

The hypothesis was rejected once (N15) and supported after the fix, for these 25
hand-chosen mutants. N15 shows two layers working together: the end-to-end fixture
caught a defect the unit tests missed, and a unit test now pins the rule directly.
Hand-chosen mutants are not exhaustive. N14 is caught only because the trace must
stay empty: `Topology.latency` would also reject the unknown node, a defense in depth.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | pre-`c92e786` tree | N15 survived `test`; caught by `verify` |
| 2026-10-20 | `c92e786` | Control passed; 25/25 mutants killed |

[Methodology](methodology.md) · [Testing strategy](../02-architecture/testing-strategy.md)

---
title: "EXP-0005 — Five-node flood trace: prediction and repeatability"
type: experiment
status: verified
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# EXP-0005 — Five-node flood trace: prediction and repeatability

## Question and hypothesis

Does the v0.2 network produce exactly the trace predicted by hand from the
[ADR-0006](../05-decisions/0006-virtual-network-model.md) rules, and the same trace
on every run? Hypothesis: the packaged demo's output equals the hand-written
fixture byte for byte, in two separate JVM runs. Any differing line is a counterexample.

## Method and controls

Scenario `flood-once`: nodes n1–n5. Bidirectional links and latencies: n1–n2 = 1,
n1–n3 = 4, n2–n3 = 2, n2–n4 = 3, n3–n5 = 1, n4–n5 = 2 (12 directed links). n1 sends
`Rumor(hello, hops=1)` to its neighbors at tick 0. Each other node forwards its
first rumor to every neighbor except the sender, with `hops + 1`, and ignores
repeats. Event budget 100. No RNG.

**Prediction before execution.** The expected trace was derived by hand from the
rules (start order, send order, `sentAt + latency`, insertion-sequence ties). It
was written to `src/test/fixtures/flood-once.trace` and its SHA-256 recorded
(`5cded30adc611e9ae3715d95e103bb12e3cd6de8c06911cd98f83def19c268f8`) **before** the
network code was first run. Key predictions:
- n3 hears via n2 at t=3, before the direct copy at t=4: the lowest-latency path
  wins, not the fewest hops.
- Three deliveries share t=4 and run in send order #2, #4, #6.
- 8 sent, 8 delivered, 0 dropped, 13 events (5 starts plus 8 deliveries), idle at t=7.

## Reproducibility record

Executed 2026-10-20 in a Claude Code cloud session: Ubuntu 24.04.5 LTS, Linux 6.18
x86_64, Eclipse Temurin 25.0.4.1+1 (checksum-verified download). Clean checkout of
`c92e786a39468a91b682233410fc3c89491789b1`. Command: `java tools/Chronos.java verify`,
which runs `java -jar build/chronos.jar` twice and compares each output with the
fixture. Also run by hand: `java -jar build/chronos.jar`.

## Observations

- First run of the new code, then again at clean `c92e786`: `verify` reported
  "packaged demos matched their fixtures and repeated traces".
- `build/demo-trace.txt` SHA-256 = `5cded30a…` = the fixture = the pre-run prediction.
- Unit test `FloodScenarioTest.repeatedRunsProduceIdenticalTraces` (equal event
  lists and rendered text across two in-process runs) passed.
- The v0.1 ordering demo (`… ordering`) still matched its fixture; its output
  SHA-256 `df4e7972…` is identical to the v0.1 demo trace.

## Analysis and limitations

The hypothesis is supported for this scenario, revision, and JDK. The hand
prediction matching the output is evidence that the delivery rules are
implemented as written, and that the student can trace them manually. One
fault-free, fixed-latency scenario does not show behavior under loss, crashes,
random latency, or other topologies. It is not a performance measurement or a
consensus result.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | `c92e786` | Output = hand prediction, twice; repeat test passed (Temurin 25) |

[Methodology](methodology.md) · [ADR-0006](../05-decisions/0006-virtual-network-model.md)

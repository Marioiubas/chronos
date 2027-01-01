---
title: "EXP-0116 — When does IntelligenceOS say that a record was made? (ADR-0076, before W3)"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# EXP-0116 — When does IntelligenceOS say that a record was made? (ADR-0076, before W3)

## Question

[W2](EXP-0115-intelligenceos-control-harness.md) found an error of the model: a record's time was wrong if its program had been held just before the write. What is right, and does a corrected model agree with the real programs where ages matter?

**Answer: yes, in all 3,796 random runs that say something.** The first models were wrong in 99 of them.

## What was wrong

Read from `src/ledger.rs`, `append`, which is the same in this at both commits, and from `src/posture.rs`, `staleness`.

| | The first models | The source |
|---|---|---|
| **When the time is taken** | At the write | Before the program asks for its turn to write, so right after the step before |
| **How exactly** | To the tick | Whole seconds; a second is ten ticks |
| **Evidence at its greatest age** | Counts | Does not: time goes on within a tick, so it is a little older |
| A request that waits for the gateway's ledger | At the write | After that wait. Read from the source only |

The first one matters most: **the program is the more careful one.** It never takes evidence for younger than it is.

## The corrected models

`intelos-control-209ae9f+m2` and `intelos-control-f9a021b+m2`: the same commits, the same source, with these rules. The first two models stay as recorded, because predictions name them: their 136 predictions of W2 come out as before.

## Versions

| Item | Value |
|---|---|
| IntelligenceOS | `209ae9f` and `f9a021b`, built by the harness at `675ed8e` from a clean tree |
| Chronos | The commit that adds this page |
| Machine | Linux x86_64 container, 4 cores |

The real runs are implementation tests on one host. The model's runs are simulated results.

## The comparison

1,900 random scenarios, each run once at each commit. They have a greatest age of 4 to 30 s, programs that are held up to 20 s, and a clock that is set by up to 350 s.

| | `209ae9f` | `f9a021b` |
|---|---|---|
| Runs | 1,900 | 1,900 |
| Say nothing | 2 | 2 |
| The first model is wrong | 48 | 51 |
| The corrected model is wrong | **0** | **0** |

- **The first 1,200 found a mistake in the correction:** it took the time one tick too late, which showed in one scenario. After that was corrected, all were compared again, and **700 new ones** had no difference.
- **The runs that say nothing** are limits of the harness, in one scenario each: two requests in the gateway at once, and a pause in a request that no gateway had taken.
- **The 68 scenarios of W2** and the one that showed the error agree too, with the runs that EXP-0115 recorded.
- [`real-answers-ages.jsonl`](data/exp-0116/real-answers-ages.jsonl) keeps 155 of the scenarios with the real answers: each in which a first model was wrong, and some others. `cargo test` compares them. [`generate.py.txt`](data/exp-0116/generate.py.txt) is the script that drew them (seeds 2 to 5; seed 1 held no request).

**W3 must treat all of these as known.**

## Would a test notice?

Six errors were put into the new rules, one at a time: no whole seconds, rounding towards zero, the time of the write, a wait that is forgotten, a clock without what was set, and evidence that counts at its limit. A test notices each.

**Chronos's own checks** ran before the commit: `cargo test --release` 1,145 passed, 0 failed, 6 ignored as before; clippy and the format clean; `corpus-check` 25 of 25; `java tools/Chronos.java verify` passed.

## Limits

- **One reading of the source,** as before.
- The ledger lock of the gateway was not compared with the real program: the harness cannot put two requests in order there.
- A tick is still no length of time. That a second has ten of them is the harness's choice, in which five seconds of refresh are 50 ticks.

## AI assistance

Claude Code found the error, corrected the model and wrote this record. The student should be able to say why it is safe that a record looks older than it is, and why the opposite would not be.

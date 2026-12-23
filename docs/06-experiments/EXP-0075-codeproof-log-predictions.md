---
title: "EXP-0075 — What does the log model predict for CodeProof, and do generated schedules find more? (ADR-0069 L3)"
type: experiment
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# EXP-0075 — What does the log model predict for CodeProof, and do generated schedules find more? (ADR-0069 L3)

## Question

If Chronos kills and pauses writers at every step and changes their clocks, does the log model fail in a way that was not known? What
exactly does the model predict for the scenarios that the real program is to run?

**Answer.** 30,567 generated runs show no new cause of failure. They show three new forms of known ones, and one wrong check of
Chronos. 33 scenarios and their predictions are committed. **No campaign run of CodeProof has been made.**

## Kind of result

**Simulated results.** Nothing here ran CodeProof. A prediction that comes true later will be evidence for the model. One that does
not may be an error in the model, in the harness, in the prediction, or in CodeProof.

## Method

| Item | Value |
|---|---|
| Model | `codeproof-log-1.0.0-rc.5`, read from CodeProof `17f3220` |
| Search | Five `chronos-space/2` files, every combination tried. Committed in `0ac5d0f`, before their first run |
| Code of the tables | `3eeb01f` for the search, `0a9908f` for the predictions; clean trees, Rust 1.97.0, Linux x86_64 |
| Predictions | 33 scenarios in [`rust/differential/codeproof-1.0.0-rc.5/`](../../rust/differential/codeproof-1.0.0-rc.5/), 1,000 seeds each |

```sh
rust/target/release/chronos explore docs/06-experiments/data/exp-0075/spaces/log-three-writers.json build/x
rust/target/release/chronos predict rust/differential/codeproof-1.0.0-rc.5/two-takeovers.json build/p runs=1000
```

## The search

| Space | Events, at most | Runs | Runs that break a check |
|---|---|---|---|
| `log-kills` | Two kills, at any step of any of three gates and an append | 4,657 | 1,432 |
| `log-two-gates` | Two pauses and a kill; two gates start together | 7,650 | 3,400 |
| `log-revocation` | Two pauses and a kill; a revocation and a record that needs the key | 7,650 | 1,800 |
| `log-three-writers` | Two pauses and a second kill; a dead lock is there already | 9,375 | 2,688 |
| `log-clocks` | Two clock changes, or one and a kill | 1,235, and 116 impossible ones | 657 |

A kill and a pause each struck every step. The numbers count combinations. They say nothing about how often such a failure happens.
[`classes.csv`](data/exp-0075/classes.csv) has each set of failed checks with its smallest example.

- **No new cause.** Every failure comes from a clock change, a kill at one of the three steps of
  [EXP-0074](EXP-0074-codeproof-log-model.md), a dead lock taken over twice, or two gates at once.
- **Two gates need no fault to break `l7b`.** It is enough that they start together and the one with the older layer logs second.
- **Two takeovers can put both entries on one line.** Then nobody can read the log, although no killed writer wrote there. They can also
  leave a valid log.
- **A clock that runs ahead is as bad as one set back.** The append after the correction, with the right time, spoils the log.
- **`l2` fails only when two writers take over one dead lock, and then only with two pauses.** `l5` never failed in the search, because the
  revocation space has no double takeover. The scenario `revoked-two-takeovers` adds one.

## A wrong check, corrected

`l3` says that a log still verifies after an append that reported success. It looked at the log when the append exited. If another writer
was killed halfway through an entry just before that, `l3` blamed the append, which had done its work correctly. It now looks at the log
as the append's own last write left it.

- 26 of the 30,567 runs lose this failure. Each still reports `l4`, the damage of the killed writer. Nothing else changes, and no trace does.
- No verdict of EXP-0074 changes. The wording of `l3`'s message does, so its reports are not byte for byte what this build writes.
- **The model keeps its name**, because no prediction had used it yet. From now on its rules do not change.

## The predictions

The full table is [`predictions.csv`](data/exp-0075/predictions.csv). 13 scenarios say that a trial showed their result, or part of it. 20 are not tried.

| Group | Scenarios | Predicted |
|---|---|---|
| Known failures | clock back (2), killed before the newline, half an entry, two takeovers, a lock without text (3) | as the trials |
| New failures | a clock corrected, a gate on a spoiled line, a revocation in a double takeover, takeovers on one line, a lock removed after its owner's newline, two gates | `l1`, `l2`, `l3`, `l5`, `l6` or `l7b` fails |
| No failure | three controls, a gate killed at nine steps, a writer killed at a takeover, a revocation while waiting, an older and a newer layer with one gate | every check that applies holds |
| No delay | three appends, two gates, two takeovers | the first always valid; the others give two and four results |

- **Small delays do not matter where they should not.** 30 scenarios give one result for all 1,000 seeds. So a different result on the real program is not
  the scenario's own chance.
- **The group without delays is there to be fair.** The model gives a damaged log in 49 of 1,000 seeds of `no-delay-takeovers`. This is a
  number about the model's steps, not a probability for CodeProof.
- **Every check is predicted to hold somewhere and, except `l7`, to fail somewhere.** I had left out a scenario in which `l7b`
  holds. A test noticed.

## Data

In [`data/exp-0075/`](data/exp-0075/): the spaces, their coverage, the classes, and the predictions with their manifests. The tables of single runs are not
committed. [`not-committed.sha256`](data/exp-0075/not-committed.sha256) has their digests, and `explore` writes them again. A test
compares the predictions byte for byte.

## Limits

- **There is no campaign file yet.** It has to name the harness's commit and the digest of the binary, and neither exists before L2.
- **At most three events, on a coarse grid.** Longer chains of faults were not tried.
- **The order may be freer on a real machine.** In 36,000 more seeds of `no-delay-*`, with delays of up to 2, 5, 60 and 200 ticks, only the longest gave
  new results: there the first append is still running when the others start. A result outside the prediction is still possible, and
  would be an under-specified prediction.
- **The scenarios were chosen by the author of the model**, who knew the trials. An independent review is outstanding.

## AI assistance

Claude wrote the generator, the spaces, the scenarios, the correction and this record. The student should be able to explain why the spaces were
committed before they ran, and why a scenario must give the same result for every seed before a real run can disagree with it.

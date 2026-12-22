---
title: "EXP-0065 — A baseline of both ComputeMesh lines before their merge (ADR-0063 U1)"
type: experiment
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# EXP-0065 — A baseline of both ComputeMesh lines before their merge (ADR-0063 U1)

## Question

1. Does each unmerged build still reproduce everything its line recorded?
2. Would the check notice a mistake in the merge?

## Method

- **Builds.** This branch's model at `ea814a0` (`67e57b6` changed only documents), and the
  other line's at `f49c0d6` (its head `3e8b316` added only records). Rust 1.97.0, release,
  Linux container. No ComputeMesh process was run.
- **The baseline.** [`rust/tests/baseline/adr-0063.tsv`](../../rust/tests/baseline/adr-0063.tsv)
  has one row per output: the command, its exit status, and the output's SHA-256. The
  inputs of a recorded prediction or differential were found by the hashes and file names
  inside it, not by guessing paths.
- **The test.** `rust/tests/baseline.rs` runs each command once and compares. The same
  file ran on both lines.
- **The rc.4 to rc.7 predictions.** Their recorded copies are on the owner's Mac. They
  were hashed there and the other line's build was compared with those hashes.
- **Deliberate breaks.** One rule or row was changed at a time in a scratch copy, and the
  test had to fail.

## Observations

| Output | This line | Other line | Both | Rows |
|---|---|---|---|---|
| Predictions | 41 | 101 | 5 | 147 |
| Invariant reports | 34 | 101 | 16 | 151 |
| Traces | 34 | 40 | 16 | 90 |
| Differentials (JSON) | 109 | 38 | 14 | 161 |
| Differentials (CSV, without the build lines) | 109 | 38 | 14 | 161 |
| **All** | **327** | **318** | **65** | **710** |

**Reproduced: 710 of 710**, from 494 commands. That includes every prediction (46 here,
33 there) and differential (123 here, 52 there) committed on either branch, and the 57
recorded on the Mac.

**Deliberate breaks: 12 of 12 caught**, in the end.

| Break | Outputs that differed |
|---|---|
| One recorded hash changed | 1 |
| rc.3 also counts losses in `restarts` | 8 |
| rc.3 fails a task after 6 losses, not 5 | 8 |
| rc.4 and later forget losses in `restarts` | 38 |
| rc.5 and later send before the start is on disk | 56 |
| rc.6 and later lose the CM13-05 rule | 6 |
| rc.7 and later lose the CM13-06 rule | 4 |
| rc.3 resets its backoff after 30 s, not 60 | 4, then 16 with the probes |
| rc.4 and later reset after 30 s, not 60 | **0**, then 16 with the probes |
| rc.4 and later stop doubling at 30 s, not 300 | **0**, then 5 with the probes |
| rc.3 times a run one tick longer | 28 (with the probes) |
| rc.4 and later time a run two ticks shorter | 10 (with the probes) |

The first seven breaks were run before the probes existed; the
probes only add rows.

**Why there are probes.** Two breaks were missed at first: no recorded rc.4 to rc.9
scenario has a run near 60 seconds or a long enough crash loop. 35 probe scenarios (five for
each of seven model names) were added: a long run, the backoff limit, the exact reset
boundary, and a service and a batch run under jitter 3 and loss 100 per mille.

**What the boundary probe found.** The two models time a run differently. With 24
replicas whose last runs are each one tick longer, rc.3 gives 129 restarts and rc.4 to
rc.9 give 131. ComputeMesh compares the worker's own `duration_ms` with 60 seconds
(`src/scheduler.rs`, read at `101532e`, `0ed3df1` and `e4a7c96`), as this branch's
model does. The other line's ADR records its way as an approximation. No recorded
scenario comes near the boundary, so no recorded verdict is affected.

## Analysis and limitations

- **What it establishes.** The recorded results still follow from the committed files,
  and a merge that changes one of these outputs will fail a test.
- **What it does not.** It does not show that the predictions are right, only that they
  are the same. It says nothing about ComputeMesh.
- **Coverage.** The breaks show it notices these mistakes, not every mistake. Failed
  commits are covered by one scenario per version, `health` only for rc.3.
- **Not in the baseline.**
  - rc.4 to rc.7 comparisons, whose observations are only on the owner's Mac.
  - Traces of rc.4 to rc.9 service runs, whose text may change (ADR-0063, question 2). They
    are covered indirectly: each invariant report holds its trace's hash (found in U2).
  - Evidence manifests, which name the build.
  - EXP-0064's translated inputs, which U4 turns into tests.

## Run history

- 2026-12-22: the script that built the first version let a second recorded file hide the
  first when both came from one command. Counting the sources showed it. With every source
  checked, seven of EXP-0053's predictions differed, in one field: they name their scenario
  `worker-kill-rc3.json`, an identical copy. The script now uses the copy with that name,
  and all match.
- 2026-12-22: the first boundary probe could not tell a reset from none, because restarts
  happen only at the 15-tick housekeeping. It was redesigned before being recorded.
